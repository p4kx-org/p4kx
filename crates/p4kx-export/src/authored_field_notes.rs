// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::borrow::Cow;

use p4kx_extraction::{SourceValue, StructValue, Value, ValueError};

use super::{Fact, Observed};
use crate::source_fields::{FieldError, FieldViolation};
use crate::{CatalogError, ExportAccountingError};

pub(in crate::catalog_v3) enum DiagnosticField<'name> {
    Property(&'name str),
    Element(&'name str, usize),
}

impl<'name> From<&'name str> for DiagnosticField<'name> {
    fn from(name: &'name str) -> Self {
        Self::Property(name)
    }
}

impl<'name> From<(&'name str, usize)> for DiagnosticField<'name> {
    fn from((name, index): (&'name str, usize)) -> Self {
        Self::Element(name, index)
    }
}

impl<'name> DiagnosticField<'name> {
    fn label(self) -> Cow<'name, str> {
        match self {
            Self::Property(name) => Cow::Borrowed(name),
            Self::Element(name, index) => Cow::Owned(format!("{name}[{index}]")),
        }
    }
}

#[cfg(test)]
#[path = "authored_field_notes_tests.rs"]
mod tests;

impl<'scope, 'read, 'source> Observed<'_, 'scope, 'read, 'source> {
    pub(super) fn unsupported<T>(
        &self,
        fact: &Fact<'scope, 'read, 'source>,
        source: &StructValue<'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<SourceValue<T>, CatalogError> {
        if self.input.collects_field_diagnostics() {
            notes.push(self.variant_note(fact, source, |source_type, field| {
                FieldError::Unsupported { source_type, field }
            })?);
        } else {
            self.check_projected_field(fact.value())?;
            self.capture.check_parent(source)?;
        }
        Ok(SourceValue::Unsupported)
    }

    pub(in crate::catalog_v3) fn note_retained_variant(
        &self,
        notes: &mut Vec<FieldError>,
    ) -> Result<(), CatalogError> {
        let owner = self
            .owner
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let structure = self.structure()?;
        if !self.input.collects_field_diagnostics() {
            return Ok(());
        }
        notes.push(self.variant_note(owner, structure, |source_type, field| {
            FieldError::RetainedVariant { source_type, field }
        })?);
        Ok(())
    }

    fn variant_note(
        &self,
        fact: &Fact<'scope, 'read, 'source>,
        source: &StructValue<'source>,
        note: impl FnOnce(String, String) -> FieldError,
    ) -> Result<FieldError, CatalogError> {
        let path = self.originals.logical_path(fact)?;
        let body = self.capture.unsupported_type(source, &path)?;
        Ok(note(source.type_name().to_owned(), path).with_body(body))
    }

    pub(super) fn rejected_declaration(
        &self,
        fact: &Fact<'scope, 'read, 'source>,
        error: Option<ValueError>,
        notes: &mut Vec<FieldError>,
    ) -> Result<(), CatalogError> {
        if let Some(path) = self.diagnostic_path(fact.field().value())? {
            let violation =
                FieldViolation::rejected_declaration(self.structure()?, &path, fact.field(), error);
            notes.push(self.field_note(violation)?);
        }
        Ok(())
    }

    pub(in crate::catalog_v3) fn failure<'name, T>(
        &self,
        name: impl Into<DiagnosticField<'name>>,
        value: &Value<'source>,
        expected: &'static str,
        notes: &mut Vec<FieldError>,
    ) -> Result<SourceValue<T>, CatalogError> {
        if let Some(path) = self.diagnostic_path(value)? {
            let label = name.into().label();
            let violation =
                FieldViolation::invalid(self.structure()?, &path, &label, value, expected);
            notes.push(self.field_note(violation)?);
        }
        Ok(if matches!(value, Value::Error(_)) {
            SourceValue::Unreadable
        } else {
            SourceValue::Invalid
        })
    }

    fn field_note(
        &self,
        violation: FieldViolation<'_, 'source>,
    ) -> Result<FieldError, CatalogError> {
        let body = self.capture.field_failure(&violation)?;
        Ok(violation.into_error().with_body(body))
    }

    fn diagnostic_path(&self, value: &Value<'source>) -> Result<Option<String>, CatalogError> {
        if !self.input.collects_field_diagnostics() {
            self.check_projected_field(value)?;
            return Ok(None);
        }
        self.owner
            .map_or_else(
                || Ok(String::new()),
                |owner| self.originals.logical_path(owner),
            )
            .map(Some)
    }

    fn check_projected_field(&self, value: &Value<'source>) -> Result<(), CatalogError> {
        let parent = self.structure()?;
        let fact = self.originals.fact(value)?;
        fact.check_input(self.input)?;
        self.capture.check_context(
            self.originals.sources(),
            &self.input.origins().dataforge,
            self.originals.record_index(),
        )?;
        self.capture.check_parent(parent)?;
        self.originals.check_guard_parent(parent, fact)
    }
}
