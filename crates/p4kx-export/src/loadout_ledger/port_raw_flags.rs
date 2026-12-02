// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::PortDefinition;
use p4kx_extraction::{
    SharedFieldOrigin, SourceScope, SourceUseRole, SourceUses, SourceValue, SourcedValue,
};

use super::DefinitionFacts;
use crate::{CatalogError, ExportAccountingError};

impl DefinitionFacts {
    pub(super) fn bind_raw_flags(
        &self,
        definition: &PortDefinition,
        scope: &SourceScope,
        sources: &SourceUses,
        shared: &SharedFieldOrigin,
    ) -> Result<SourcedValue<String>, CatalogError> {
        let raw = self
            .flags
            .map_value(|_| Ok(definition.flags().to_owned()))?;
        if matches!(raw, SourceValue::Absent | SourceValue::Unreadable) {
            return Ok(sources.value_with_shared_origin(
                raw,
                shared,
                &self.flags.inputs,
                self.flags.complete,
            )?);
        }
        // A declared field appends its observed value use after all declaration selectors.
        let (value, declaration) = self
            .flags
            .inputs
            .split_last()
            .ok_or(ExportAccountingError::MissingFieldInspection)?;
        let mut inputs = Vec::with_capacity(self.flags.inputs.len());
        inputs.extend_from_slice(declaration);
        inputs.push(scope.at_observed_location(value, SourceUseRole::Payload)?);
        Ok(sources.value_with_shared_origin(raw, shared, &inputs, self.flags.complete)?)
    }
}
