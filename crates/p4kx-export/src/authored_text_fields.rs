// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{DataType, SourceUseRole, SourceValue, SourcedValue, Value};

use super::{Fact, Observed};
use crate::CatalogError;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_read::original::OriginalValuePart;
use crate::catalog_text_contract::{GameTextRef, PublicNameRef};
use crate::catalog_v3::authored_fields::DiagnosticField;
use crate::catalog_v3::authored_fields::locale_input::AuthoredLocaleInput;
use crate::source_fields::FieldError;

impl<'scope, 'read, 'source> Observed<'_, 'scope, 'read, 'source> {
    pub(in crate::catalog_v3) fn public_name_input(
        &self,
        name: &str,
        projection: &CatalogProjection<'_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<(SourcedValue<PublicNameRef>, AuthoredLocaleInput<'source>), CatalogError> {
        self.locale_input(name, notes, |fact| projection.public_name_fact(fact))
    }

    pub(in crate::catalog_v3) fn protected_locale_input(
        &self,
        name: &str,
        projection: &CatalogProjection<'_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<(SourcedValue<GameTextRef>, AuthoredLocaleInput<'source>), CatalogError> {
        self.locale_input(name, notes, |fact| projection.protected_locale_fact(fact))
    }

    pub(in crate::catalog_v3) fn locale_input<T>(
        &self,
        name: &str,
        notes: &mut Vec<FieldError>,
        retain: impl FnOnce(&Fact<'scope, 'read, 'source>) -> Result<T, CatalogError>,
    ) -> Result<(SourcedValue<T>, AuthoredLocaleInput<'source>), CatalogError> {
        let mut selector = None;
        let pair = self.locale(name, notes, |fact| {
            let Value::Locale(token) = fact.value() else {
                return Err(crate::ExportAccountingError::ConflictingSourceDatum.into());
            };
            if fact.collects_evidence() {
                selector = Some(fact.observe(OriginalValuePart::Value, SourceUseRole::Selector)?);
            }
            Ok((retain(fact)?, *token))
        })?;
        let (value, key) = pair.unzip();
        Ok((value, AuthoredLocaleInput::new(key, selector)))
    }

    pub(in crate::catalog_v3) fn public_name(
        &self,
        name: &str,
        projection: &CatalogProjection<'_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<SourcedValue<PublicNameRef>, CatalogError> {
        self.locale(name, notes, |fact| projection.public_name_fact(fact))
    }

    pub(in crate::catalog_v3) fn nonempty_public_name(
        &self,
        name: &str,
        projection: &CatalogProjection<'_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<SourcedValue<PublicNameRef>, CatalogError> {
        let Some((_, fact)) = self.originals.field(self.owner, name)? else {
            return self.absent();
        };
        if matches!(fact.value(), Value::Locale(key) if key.is_empty() || p4kx_extraction::is_placeholder_key(key))
        {
            return self.bind_field(
                fact,
                OriginalValuePart::Value,
                SourceValue::Absent,
                SourceUseRole::Selector,
            );
        }
        self.locale_cell(name, fact, notes, |fact| projection.public_name_fact(fact))
    }

    pub(in crate::catalog_v3) fn port_display_name(
        &self,
        projection: &CatalogProjection<'_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<SourcedValue<PublicNameRef>, CatalogError> {
        const FIELD: &str = "DisplayName";
        let Some((_, fact)) = self.originals.field(self.owner, FIELD)? else {
            return self.absent();
        };
        let state = match fact.value() {
            Value::Locale("") => SourceValue::Absent,
            Value::String(_) | Value::Enum(_) => SourceValue::Unsupported,
            _ => {
                return self
                    .locale_cell(FIELD, fact, notes, |fact| projection.public_name_fact(fact));
            }
        };
        self.bind_field(
            fact,
            OriginalValuePart::Value,
            state,
            SourceUseRole::Selector,
        )
    }

    pub(in crate::catalog_v3) fn protected_locale(
        &self,
        name: &str,
        projection: &CatalogProjection<'_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<SourcedValue<GameTextRef>, CatalogError> {
        self.locale(name, notes, |fact| projection.protected_locale_fact(fact))
    }

    /// Reads ordered authored Locale occurrences in the protected text domain.
    pub(in crate::catalog_v3) fn protected_locale_array(
        &self,
        name: &str,
        projection: &CatalogProjection<'_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<SourcedValue<Vec<SourcedValue<GameTextRef>>>, CatalogError> {
        let Some((_, fact)) = self.originals.field(self.owner, name)? else {
            return self.absent();
        };
        let storage = fact.field().storage();
        let expected = "a nullable Locale array";
        let state = if storage.data_type() == DataType::Locale && storage.is_array() {
            self.array_elements(fact, name, expected, notes, |index, element, notes| {
                self.locale_cell((name, index), element, notes, |fact| {
                    projection.protected_locale_fact(fact)
                })
            })?
        } else {
            self.failure(name, fact.value(), expected, notes)?
        };
        self.bind_storage(fact, state)
    }

    /// Reads an authored Locale or a legacy String localization key in the protected domain.
    pub(in crate::catalog_v3) fn protected_locale_or_legacy_key(
        &self,
        name: &str,
        projection: &CatalogProjection<'_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<SourcedValue<GameTextRef>, CatalogError> {
        if let Some((_, fact)) = self.originals.field(self.owner, name)?
            && matches!(fact.value(), Value::String(_))
        {
            return projection.description_fact(fact);
        }
        self.protected_locale(name, projection, notes)
    }

    /// Reads a localized or directly stored authored text in its caller's domain.
    pub(in crate::catalog_v3) fn locale_or_string<T>(
        &self,
        name: &str,
        notes: &mut Vec<FieldError>,
        localize: impl FnOnce(&Fact<'scope, 'read, 'source>) -> Result<T, CatalogError>,
        literal: impl FnOnce(&'source str) -> T,
    ) -> Result<SourcedValue<T>, CatalogError> {
        let Some((_, fact)) = self.originals.field(self.owner, name)? else {
            return self.absent();
        };
        let (state, role) = match fact.value() {
            Value::Locale(_) => (
                SourceValue::Present(localize(fact)?),
                SourceUseRole::Conversion,
            ),
            Value::String(text) => (SourceValue::Present(literal(text)), SourceUseRole::Payload),
            Value::Null => (SourceValue::Null, SourceUseRole::Selector),
            value => (
                self.failure(name, value, "a nullable Locale or String", notes)?,
                SourceUseRole::Selector,
            ),
        };
        self.bind_field(fact, OriginalValuePart::Value, state, role)
    }

    fn locale<T>(
        &self,
        name: &str,
        notes: &mut Vec<FieldError>,
        retain: impl FnOnce(&Fact<'scope, 'read, 'source>) -> Result<T, CatalogError>,
    ) -> Result<SourcedValue<T>, CatalogError> {
        let Some((_, fact)) = self.originals.field(self.owner, name)? else {
            return self.absent();
        };
        self.locale_cell(name, fact, notes, retain)
    }

    fn locale_cell<'name, T>(
        &self,
        name: impl Into<DiagnosticField<'name>>,
        fact: &Fact<'scope, 'read, 'source>,
        notes: &mut Vec<FieldError>,
        retain: impl FnOnce(&Fact<'scope, 'read, 'source>) -> Result<T, CatalogError>,
    ) -> Result<SourcedValue<T>, CatalogError> {
        let (state, role) = match fact.value() {
            Value::Locale(_) => (
                SourceValue::Present(retain(fact)?),
                SourceUseRole::Conversion,
            ),
            Value::Null => (SourceValue::Null, SourceUseRole::Selector),
            value => (
                self.failure(name, value, "a nullable Locale", notes)?,
                SourceUseRole::Selector,
            ),
        };
        self.bind_field(fact, OriginalValuePart::Value, state, role)
    }
}
