// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;
use std::sync::Arc;

use p4kx_extraction::{CancelToken, SourceUseRef, SourceValue, SourceValueState};

use super::{Cohort, VariantRead, inputs};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_query_session;
use crate::item_variant::Comparison;
use crate::variant_decision::VariantDecision;
use crate::variant_target::{self, VariantTarget};
use crate::variant_use_sets::VariantSourceUseSet;
use crate::variants::VariantMember;
use crate::{CatalogError, ExportAccountingError};

/// Values-only groups need one readability bit, even for many uncertain peers.
#[derive(Default)]
pub(super) enum ComparisonInputs {
    #[default]
    Empty,
    Checked(Vec<Comparison>),
    ValuesOnly {
        readable: bool,
    },
}

impl ComparisonInputs {
    pub(super) fn push(&mut self, input: Comparison) -> Result<(), CatalogError> {
        match (self, input) {
            (slot @ Self::Empty, proof @ Comparison::Checked(_)) => {
                *slot = Self::Checked(vec![proof]);
            }
            (Self::Checked(proofs), proof @ Comparison::Checked(_)) => proofs.push(proof),
            (slot @ Self::Empty, value) => {
                *slot = Self::ValuesOnly {
                    readable: value.readable(),
                };
            }
            (Self::ValuesOnly { readable }, Comparison::Unreadable) => *readable = false,
            (Self::ValuesOnly { .. }, Comparison::Readable) => {}
            _ => return Err(ExportAccountingError::ConflictingSourceDatum.into()),
        }
        Ok(())
    }

    const fn operands(&self) -> &[Comparison] {
        static READABLE: [Comparison; 1] = [Comparison::Readable];
        static UNREADABLE: [Comparison; 1] = [Comparison::Unreadable];
        match self {
            Self::Empty => &[],
            Self::Checked(proofs) => proofs.as_slice(),
            Self::ValuesOnly { readable: true } => &READABLE,
            Self::ValuesOnly { readable: false } => &UNREADABLE,
        }
    }
}

pub(super) struct GroupComparison {
    first: u32,
    members: usize,
    evidence: ComparisonInputs,
    selected: Vec<VariantMember>,
}

impl GroupComparison {
    pub(super) const fn new(index: u32) -> Self {
        Self {
            first: index,
            members: 0,
            evidence: ComparisonInputs::Empty,
            selected: Vec::new(),
        }
    }

    pub(super) fn observe(
        &mut self,
        member: VariantMember,
        selected: bool,
        evidence: Comparison,
    ) -> Result<(), CatalogError> {
        self.first = self.first.min(member.record_index);
        self.members += 1;
        self.evidence.push(evidence)?;
        if selected {
            self.selected.push(member);
        }
        Ok(())
    }
}

struct SharedDecision {
    set: Option<Arc<VariantSourceUseSet>>,
    no_target: VariantDecision,
    winner: Option<(VariantMember, VariantDecision)>,
    failed_source_uses: Vec<SourceUseRef>,
}

impl SharedDecision {
    fn new(
        input: &OriginalCatalogInput<'_, '_>,
        index: u32,
        evidence: Comparison,
    ) -> Result<Self, CatalogError> {
        let Comparison::Checked(evidence) = evidence else {
            return Ok(Self {
                no_target: local_variant(input, &evidence)?.decision,
                set: None,
                winner: None,
                failed_source_uses: Vec::new(),
            });
        };
        let set = Arc::new(VariantSourceUseSet::new(index, evidence.origin));
        let expanded = variant_target::bind(input, None, set.origin())?;
        Ok(Self {
            no_target: VariantDecision::shared(expanded, &set),
            set: Some(set),
            winner: None,
            failed_source_uses: evidence.failed_source_uses,
        })
    }

    fn bind(
        &mut self,
        input: &OriginalCatalogInput<'_, '_>,
        choice: Option<VariantMember>,
    ) -> Result<VariantDecision, CatalogError> {
        let Some(choice) =
            choice.filter(|_| self.no_target.expanded().state() == SourceValueState::Absent)
        else {
            return Ok(self.no_target.clone());
        };
        if let Some((winner, cell)) = &self.winner {
            if *winner != choice {
                return Err(ExportAccountingError::ConflictingSourceDatum.into());
            }
            return Ok(cell.clone());
        }
        let cell = if let Some(set) = &self.set {
            let expanded = variant_target::bind(input, Some(choice), set.origin())?;
            VariantDecision::shared(expanded, set)
        } else {
            let target = VariantTarget::read(input, choice)?;
            VariantDecision::local(input.origins().uses.value(
                SourceValue::Present(target),
                &[],
                false,
            ))
        };
        self.winner = Some((choice, cell.clone()));
        Ok(cell)
    }
}

impl<'source> Cohort<'source> {
    pub(super) fn finish(
        self,
        input: &OriginalCatalogInput<'source, 'source>,
        inspected_headers: Option<usize>,
        cancel: Option<&CancelToken>,
    ) -> Result<HashMap<u32, VariantRead>, CatalogError> {
        let uses = &input.origins().uses;
        let header_scope = inspected_headers
            .map(|count| inputs::component_census(input, count))
            .transpose()?;
        let census = Comparison::join(
            uses,
            self.census_evidence
                .operands()
                .iter()
                .chain(header_scope.iter()),
        )?;
        let mut variants = self.variants;
        for (key, comparison) in self.group_origins {
            catalog_query_session::checkpoint(cancel)?;
            let Some(owner) = comparison.selected.first() else {
                continue;
            };
            let scopes = [
                Some(&comparison.evidence),
                self.failed_stats.get(&key.components()),
                self.uncertain_types.get(key.components().kind()),
            ];
            let operands = scopes
                .into_iter()
                .flatten()
                .flat_map(ComparisonInputs::operands);
            let evidence = Comparison::join(uses, operands.chain([&census]))?;
            // Unselected peers still determine the shared set ID and its scope.
            drop(comparison.evidence);
            if comparison.members == 1 {
                variants.insert(owner.record_index, local_variant(input, &evidence)?);
                continue;
            }
            let mut proof = SharedDecision::new(input, comparison.first, evidence)?;
            for member in comparison.selected {
                catalog_query_session::checkpoint(cancel)?;
                let choice = self.bases.base_for(&key, member.guid);
                let variant = VariantRead {
                    decision: proof.bind(input, choice)?,
                    failed_source_uses: proof.failed_source_uses.clone(),
                };
                variants.insert(member.record_index, variant);
            }
        }
        Ok(variants)
    }
}

pub(super) fn local_variant(
    input: &OriginalCatalogInput<'_, '_>,
    evidence: &Comparison,
) -> Result<VariantRead, CatalogError> {
    let Comparison::Checked(evidence) = evidence else {
        let state = if evidence.readable() {
            SourceValue::Absent
        } else {
            SourceValue::Unreadable
        };
        return Ok(VariantRead {
            decision: VariantDecision::local(input.origins().uses.value(state, &[], false)),
            failed_source_uses: Vec::new(),
        });
    };
    let expanded = variant_target::bind(input, None, &evidence.origin)?;
    Ok(VariantRead {
        decision: VariantDecision::local(expanded),
        failed_source_uses: evidence.failed_source_uses.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::{CatalogError, Comparison, ComparisonInputs};

    #[test]
    fn values_only_peers_share_one_operand_after_a_failure() -> Result<(), CatalogError> {
        let mut inputs = ComparisonInputs::default();
        for operand in [
            Comparison::Readable,
            Comparison::Unreadable,
            Comparison::Unreadable,
            Comparison::Readable,
        ] {
            inputs.push(operand)?;
        }
        assert!(
            matches!(inputs.operands(), [Comparison::Unreadable]),
            "the last readable peer cannot erase an earlier failure or add another operand"
        );
        Ok(())
    }
}
