// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

#[cfg(test)]
use std::cell::Cell;

use p4kx_extraction::{
    EvidenceMode, ProvenanceMode, SourceUse, SourceUseRef, SourceUseRole, SourceUses, SourceValue,
    SourcedValue, Value,
};

use super::{OriginalDatum, OriginalValueFact, OriginalValuePart};
use crate::{CatalogError, ExportAccountingError};

#[cfg(test)]
thread_local! {
    static OBSERVATIONS: Cell<usize> = const { Cell::new(0) };
}

impl OriginalValueFact<'_, '_, '_> {
    #[cfg(test)]
    pub(crate) fn observation_count() -> usize {
        OBSERVATIONS.get()
    }

    pub(crate) fn collects_evidence(&self) -> bool {
        self.scope().sources().evidence_mode() == EvidenceMode::Checked
    }

    /// Records a selected value or a mandatory failed read.
    pub(crate) fn observe_selection(
        &self,
        retain: impl FnOnce(SourceUse) -> Result<(), CatalogError>,
    ) -> Result<(), CatalogError> {
        let role = if matches!(self.value(), Value::Error(_)) {
            SourceUseRole::Attempted
        } else if self.collects_evidence() {
            SourceUseRole::Selector
        } else {
            return Ok(());
        };
        retain(self.observe(OriginalValuePart::Value, role)?)
    }

    /// Binds a retained fact to the original input used at this exact visit.
    pub(crate) fn bind<T>(
        &self,
        part: OriginalValuePart,
        value: SourceValue<T>,
        role: SourceUseRole,
        complete: bool,
    ) -> Result<OriginalDatum<T>, CatalogError> {
        let readable = readable(&value)?;
        let role = if readable {
            role
        } else {
            SourceUseRole::Attempted
        };
        if role != SourceUseRole::Attempted && !self.collects_evidence() {
            return Ok(OriginalDatum::observed(value, Vec::new(), false));
        }
        let input = self.observe(part, role)?;
        Ok(OriginalDatum::observed(
            value,
            vec![input],
            complete && readable,
        ))
    }

    /// Binds an interpretation of a concrete Struct type to its selection and conversion.
    pub(crate) fn type_meaning<T>(&self, meaning: T) -> Result<SourcedValue<T>, CatalogError> {
        let checked = self.collects_evidence();
        let inputs: &[SourceUse] = if checked {
            &[
                self.observe(OriginalValuePart::ConcreteType, SourceUseRole::Selector)?,
                self.observe(OriginalValuePart::ConcreteType, SourceUseRole::Conversion)?,
            ]
        } else {
            &[]
        };
        Ok(self
            .scope()
            .sources()
            .value(SourceValue::Present(meaning), inputs, checked))
    }

    /// Retains an optional selector only for assessed projections.
    pub(crate) fn push_selector(
        &self,
        part: OriginalValuePart,
        selectors: &mut Vec<SourceUse>,
    ) -> Result<(), CatalogError> {
        if self.collects_evidence() {
            selectors.push(self.observe(part, SourceUseRole::Selector)?);
        }
        Ok(())
    }

    pub(crate) fn observe(
        &self,
        part: OriginalValuePart,
        role: SourceUseRole,
    ) -> Result<SourceUse, CatalogError> {
        #[cfg(test)]
        OBSERVATIONS.update(|count| count + 1);
        Ok(self.scope().dataforge().at(self.location(part), role)?)
    }
}

pub(crate) fn attempted_source_refs(sources: &SourceUses, uses: &[SourceUse]) -> Vec<SourceUseRef> {
    if sources.provenance_mode() != ProvenanceMode::Full {
        return Vec::new();
    }
    uses.iter()
        .filter(|used| used.role() == SourceUseRole::Attempted)
        .map(|used| used.reference().clone())
        .collect()
}

const fn readable<T>(value: &SourceValue<T>) -> Result<bool, ExportAccountingError> {
    match value {
        SourceValue::Present(_)
        | SourceValue::Absent
        | SourceValue::Null
        | SourceValue::Unsupported
        | SourceValue::Invalid => Ok(true),
        SourceValue::Unreadable => Ok(false),
        _ => Err(ExportAccountingError::ConflictingSourceDatum),
    }
}
