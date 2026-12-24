// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{EvidenceMode, SourceUses, SourcedValue};

use crate::playability_rules::PurchaseRank;
use crate::variant_evidence::VariantEvidence;
use crate::{CatalogError, ExportAccountingError};

/// Whether an operand can decide the variant, with its proof only on checked reads.
pub(crate) enum Comparison {
    Checked(VariantEvidence),
    Readable,
    Unreadable,
}

impl Comparison {
    pub(crate) const fn from_readable(readable: bool) -> Self {
        if readable {
            Self::Readable
        } else {
            Self::Unreadable
        }
    }

    pub(crate) fn readable(&self) -> bool {
        match self {
            Self::Checked(evidence) => evidence.origin.source_set_complete(),
            Self::Readable => true,
            Self::Unreadable => false,
        }
    }

    pub(crate) fn checked(&self) -> Result<&VariantEvidence, CatalogError> {
        match self {
            Self::Checked(evidence) => Ok(evidence),
            Self::Readable | Self::Unreadable => {
                Err(ExportAccountingError::MissingFieldInspection.into())
            }
        }
    }

    pub(crate) fn with_rank(
        &self,
        uses: &SourceUses,
        rank: &SourcedValue<PurchaseRank>,
    ) -> Result<Self, CatalogError> {
        let ranked = rank.value().is_some();
        if uses.evidence_mode() == EvidenceMode::ValuesOnly {
            uses.origin_with_origins([rank.origin()], false)?;
            return Self::join(uses, [self, &Self::from_readable(ranked)]);
        }
        let evidence = VariantEvidence::from_origin(rank.origin().clone());
        VariantEvidence::join(uses, [self.checked()?, &evidence], ranked).map(Self::Checked)
    }

    pub(crate) fn join<'read>(
        uses: &SourceUses,
        inputs: impl IntoIterator<Item = &'read Self>,
    ) -> Result<Self, CatalogError> {
        let inputs = inputs.into_iter();
        match uses.evidence_mode() {
            EvidenceMode::Checked => {
                VariantEvidence::try_join(uses, inputs.map(Self::checked), true).map(Self::Checked)
            }
            EvidenceMode::ValuesOnly => {
                let mut readable = true;
                for input in inputs {
                    match input {
                        Self::Readable => {}
                        Self::Unreadable => readable = false,
                        Self::Checked(_) => {
                            return Err(ExportAccountingError::ConflictingSourceDatum.into());
                        }
                    }
                }
                Ok(Self::from_readable(readable))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use p4kx_extraction::{EvidenceMode, SourceEvidenceError, SourceUses, SourceValue};

    use super::{CatalogError, Comparison, PurchaseRank};

    #[test]
    fn unassessed_rank_cannot_cross_inventories() {
        let uses = SourceUses::for_field_projection(EvidenceMode::ValuesOnly);
        let foreign = SourceUses::for_field_projection(EvidenceMode::ValuesOnly);
        let rank = foreign.value(SourceValue::Present(PurchaseRank::Player), &[], false);
        assert!(
            matches!(
                Comparison::Readable.with_rank(&uses, &rank),
                Err(CatalogError::SourceEvidence(
                    SourceEvidenceError::ForeignEvidence
                ))
            ),
            "an unassessed purchase rank still belongs to one source inventory"
        );
    }
}
