// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{SourceUse, SourceUseRole, SourceUses, SourceValue};

use crate::catalog_read::original::{OriginalValueFact, OriginalValuePart};
use crate::contract_facts::{FactLayer, Stated};
use crate::{CatalogError, ExportAccountingError};

#[derive(Clone, Copy, Default)]
enum DecisionFailure {
    #[default]
    None,
    MissingTemplate,
    Other,
}

impl DecisionFailure {
    const fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::None, failure) | (failure, Self::None) => failure,
            _ => Self::Other,
        }
    }
}

#[derive(Default)]
pub(super) struct Evidence {
    selectors: Vec<SourceUse>,
    failure: DecisionFailure,
}

impl Evidence {
    pub(super) fn consult(
        &mut self,
        fact: &OriginalValueFact<'_, '_, '_>,
    ) -> Result<(), CatalogError> {
        fact.observe_selection(|used| self.retain(used))
    }

    pub(super) fn retain(&mut self, used: SourceUse) -> Result<(), CatalogError> {
        if used.role() == SourceUseRole::Attempted {
            self.failure = DecisionFailure::Other;
            return Ok(());
        }
        if used.role() != SourceUseRole::Selector {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        self.selectors
            .try_reserve(1)
            .map_err(CatalogError::SourceUseAllocation)?;
        self.selectors.push(used);
        Ok(())
    }

    pub(super) const fn note_missing_template(&mut self) {
        self.failure = self.failure.merge(DecisionFailure::MissingTemplate);
    }

    pub(super) fn extend(&mut self, other: &Self) -> Result<(), CatalogError> {
        extend(&mut self.selectors, &other.selectors)?;
        self.failure = self.failure.merge(other.failure);
        Ok(())
    }
}

pub(crate) fn consult(
    uses: &mut Vec<SourceUse>,
    fact: &OriginalValueFact<'_, '_, '_>,
) -> Result<(), CatalogError> {
    fact.observe_selection(|used| retain(uses, used))
}

pub(crate) fn retain(uses: &mut Vec<SourceUse>, source: SourceUse) -> Result<(), CatalogError> {
    uses.try_reserve(1)
        .map_err(CatalogError::SourceUseAllocation)?;
    uses.push(source);
    Ok(())
}

pub(crate) fn extend(into: &mut Vec<SourceUse>, inputs: &[SourceUse]) -> Result<(), CatalogError> {
    into.try_reserve(inputs.len())
        .map_err(CatalogError::SourceUseAllocation)?;
    into.extend_from_slice(inputs);
    Ok(())
}

#[derive(Clone)]
pub(super) struct Selected<T> {
    value: T,
    layer: FactLayer,
    datum: Option<SourceUse>,
}

impl<T> Selected<T> {
    pub(super) fn read(
        value: T,
        layer: FactLayer,
        fact: &OriginalValueFact<'_, '_, '_>,
        role: SourceUseRole,
    ) -> Result<Self, CatalogError> {
        let datum = fact
            .collects_evidence()
            .then(|| fact.observe(OriginalValuePart::Value, role))
            .transpose()?;
        Ok(Self {
            value,
            layer,
            datum,
        })
    }
}

impl Selected<bool> {
    pub(super) fn template(value: bool, datum: Option<SourceUse>) -> Result<Self, CatalogError> {
        if datum
            .as_ref()
            .is_some_and(|used| used.role() != SourceUseRole::Payload)
        {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        Ok(Self {
            value,
            layer: FactLayer::Template,
            datum,
        })
    }
}

pub(crate) struct Choice<T> {
    selected: Option<Selected<T>>,
    evidence: Evidence,
}

impl<T: Copy> Choice<T> {
    pub(super) const fn new(selected: Option<Selected<T>>, evidence: Evidence) -> Self {
        Self { selected, evidence }
    }

    pub(super) fn inherit(
        selected: Option<Selected<T>>,
        mut evidence: Evidence,
        parent: &Self,
    ) -> Result<Self, CatalogError> {
        if selected.is_some() {
            return Ok(Self::new(selected, evidence));
        }
        evidence.extend(&parent.evidence)?;
        Ok(Self::new(parent.selected.clone(), evidence))
    }

    pub(super) const fn missing_template(&self) -> bool {
        self.selected.is_none() && matches!(self.evidence.failure, DecisionFailure::MissingTemplate)
    }

    pub(crate) fn decision(&self) -> (Option<FactLayer>, &[SourceUse], bool) {
        let layer = self.selected.as_ref().map(|selected| selected.layer);
        let complete = layer.is_some() || matches!(self.evidence.failure, DecisionFailure::None);
        (layer, &self.evidence.selectors, complete)
    }

    pub(crate) fn bind(&self, sources: &SourceUses) -> Result<Stated<T>, CatalogError> {
        let (layer, selectors, complete) = self.decision();
        let layer = sources.value(
            layer.map_or_else(|| no_value(complete), SourceValue::Present),
            selectors,
            complete,
        );
        let value = if let Some(selected) = &self.selected {
            let mut inputs = Vec::new();
            extend(&mut inputs, selectors)?;
            if let Some(datum) = &selected.datum {
                inputs
                    .try_reserve(1)
                    .map_err(CatalogError::SourceUseAllocation)?;
                inputs.push(datum.clone());
            }
            sources.value(SourceValue::Present(selected.value), &inputs, complete)
        } else {
            sources.value(no_value(complete), selectors, complete)
        };
        Ok(Stated { value, layer })
    }
}

pub(crate) const fn no_value<T>(complete: bool) -> SourceValue<T> {
    if complete {
        SourceValue::Absent
    } else {
        SourceValue::Unreadable
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use p4kx_extraction::{
        InputScope, SourceInput, SourceLocation, SourceUseRole, SourceUses, SourceValueState,
    };

    use super::{Choice, Evidence};

    #[test]
    fn unrelated_attempt_clears_sole_missing_template_evidence() -> Result<(), Box<dyn Error>> {
        let sources = SourceUses::new();
        let scope = sources.observe(SourceInput::Unknown, InputScope::Payload)?;
        let unrelated = scope.at(
            SourceLocation::DataForge {
                record_index: 0,
                field: "paramOverrides".into(),
            },
            SourceUseRole::Attempted,
        )?;
        let mut template = Evidence::default();
        template.note_missing_template();
        let choice = Choice::<bool>::new(None, template);
        assert!(
            choice.missing_template(),
            "the template is the only failed input"
        );

        let mut override_evidence = Evidence::default();
        override_evidence.retain(unrelated)?;
        let inherited = Choice::inherit(None, override_evidence, &choice)?;
        assert!(
            !inherited.missing_template(),
            "the failed override is independent of the template"
        );
        let stated = inherited.bind(&sources)?;
        assert_eq!(
            stated.value.state(),
            SourceValueState::Unreadable,
            "the canonical value stays unreadable"
        );
        assert_eq!(
            stated.layer.state(),
            SourceValueState::Unreadable,
            "the canonical layer stays unreadable"
        );
        Ok(())
    }
}
