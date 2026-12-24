// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::SourceUseRole;

use super::super::health_value_chain;
use super::{ExampleBodyCapture, ExampleBodyReceipt, ReferenceDatum, ReferenceUse};
use crate::catalog_read::original::OriginalMissingField;
use crate::{CatalogError, ExportAccountingError};

impl<'scope, 'read, 'source> ExampleBodyCapture<'scope, 'read, 'source> {
    pub(crate) fn missing_field(
        &self,
        missing: &OriginalMissingField<'_, 'scope, 'read, 'source>,
    ) -> Result<ExampleBodyReceipt, CatalogError> {
        if !std::ptr::eq(self.original_scope, missing.scope()) {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        self.frame.check_scope(missing.scope())?;
        let ancestors = missing.ancestors()?;
        if let Some(parent) = missing.parent() {
            self.check_fact(parent)?;
            health_value_chain::check(parent, &ancestors)?;
        }
        let survey = missing.survey_location()?;
        let field = self.text_datum(missing.path(), || {
            let mut inputs = missing
                .parent()
                .map_or_else(Vec::new, |parent| super::path_inputs(parent, &ancestors));
            if let Some(location) = survey {
                inputs.push(ReferenceUse::captured(location, SourceUseRole::Selector));
            }
            inputs
        })?;
        Ok(ExampleBodyReceipt::captured(
            Arc::clone(&self.frame),
            field,
            self.type_datum(missing.source().type_name(), missing.parent())?,
            ReferenceDatum::absent(),
        ))
    }
}

#[cfg(test)]
#[path = "health_example_missing_field_tests.rs"]
mod tests;
