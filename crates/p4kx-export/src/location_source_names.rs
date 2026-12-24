// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{FieldOrigin, SourceUseRole, SourceValue, SourcedValue, Value};

use crate::catalog_projection::CatalogProjection;
use crate::catalog_read::original::{OriginalFlowFields, OriginalValueFact, OriginalValuePart};
use crate::catalog_v3::authored_fields::{DiagnosticField, Observed};
use crate::location_template::LocationName;
use crate::mission_layers;
use crate::mission_location_tag::{NameVariants, Reader};
use crate::source_fields::FieldError;
use crate::{CatalogError, ExportAccountingError};

pub(super) fn read<'fields, 'scope, 'read, 'source>(
    originals: &'fields OriginalFlowFields<'scope, 'read, 'source>,
    fields: Observed<'fields, 'scope, 'read, 'source>,
    reader: &Reader<'_, 'fields, 'scope, 'read, 'source>,
    projection: &CatalogProjection<'_, 'source>,
    notes: &mut Vec<FieldError>,
) -> Result<SourcedValue<Vec<SourcedValue<LocationName>>>, CatalogError> {
    let selected = reader.variants()?;
    let Some(variants) = selected.value() else {
        return super::non_present(originals.sources(), &selected);
    };
    let fact = variants.original;
    let state = match fact.value() {
        Value::Null => SourceValue::Null,
        Value::Array(_) | Value::Struct(_) => SourceValue::Present(rows(
            originals,
            fields,
            reader,
            projection,
            variants,
            selected.origin(),
            notes,
        )?),
        value => {
            if !fact.collects_evidence() && matches!(value, Value::Error(_)) {
                fact.observe(OriginalValuePart::Value, SourceUseRole::Attempted)?;
            }
            invalid(originals, fields, fact, None, notes)?
        }
    };
    let sources = originals.sources();
    let value = sources.value_with_origins(state, &[selected.origin()])?;
    if fact.collects_evidence() && matches!(fact.value(), Value::Struct(_)) {
        let conversion = fact.observe(OriginalValuePart::Value, SourceUseRole::Conversion)?;
        let origin = sources.origin(&[conversion], true);
        return Ok(sources.add_value_origins(value, &[&origin])?);
    }
    Ok(value)
}

fn rows<'fields, 'scope, 'read, 'source>(
    originals: &'fields OriginalFlowFields<'scope, 'read, 'source>,
    fields: Observed<'fields, 'scope, 'read, 'source>,
    reader: &Reader<'_, 'fields, 'scope, 'read, 'source>,
    projection: &CatalogProjection<'_, 'source>,
    variants: &NameVariants<'fields, 'scope, 'read, 'source>,
    selection: &FieldOrigin,
    notes: &mut Vec<FieldError>,
) -> Result<Vec<SourcedValue<LocationName>>, CatalogError> {
    let sources = originals.sources();
    let values = mission_layers::items_value(variants.original.value());
    let mut rows = Vec::with_capacity(values.len());
    for (index, value) in values.iter().enumerate() {
        let fact = originals.fact(value)?;
        let (part, state) = match value {
            Value::Struct(_) => {
                let display_name =
                    projection.protected_key_field(originals, Some(fact), "string")?;
                let name = LocationName {
                    tag: reader.variant(fact, &variants.failures)?,
                    display_name: sources.add_value_origins(display_name, &[selection])?,
                };
                (OriginalValuePart::ConcreteType, SourceValue::Present(name))
            }
            Value::Null => (OriginalValuePart::Value, SourceValue::Null),
            _ => (
                OriginalValuePart::Value,
                invalid(originals, fields, fact, Some(index), notes)?,
            ),
        };
        let cell = fact
            .bind(part, state, SourceUseRole::Selector, true)?
            .into_cell(sources);
        rows.push(sources.add_value_origins(cell, &[selection])?);
    }
    Ok(rows)
}

fn invalid<'fields, 'scope, 'read, 'source, T>(
    originals: &'fields OriginalFlowFields<'scope, 'read, 'source>,
    fields: Observed<'fields, 'scope, 'read, 'source>,
    fact: &OriginalValueFact<'scope, 'read, 'source>,
    index: Option<usize>,
    notes: &mut Vec<FieldError>,
) -> Result<SourceValue<T>, CatalogError> {
    let owner = originals
        .owner_of(originals.guard_parent(fact)?)?
        .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
    let name = index.map_or(DiagnosticField::Property("variants"), |i| {
        DiagnosticField::Element("variants", i)
    });
    fields.at_owner(owner).failure(
        name,
        fact.value(),
        "a nullable location-name Struct or collection",
        notes,
    )
}
