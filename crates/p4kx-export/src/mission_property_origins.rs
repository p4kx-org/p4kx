// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::{FieldOrigin, SourceUseRole, StructValue, Value};
use serde::Serializer;

use crate::catalog_read::original::{OriginalFlowFields, OriginalValuePart};
use crate::template_property_kind::PropertyValueKind;
use crate::{CatalogError, ExportAccountingError};

pub(crate) type Origins = BTreeMap<String, FieldOrigin>;

pub(crate) const EVIDENCE: &str = "MissionPropertyFieldOrigins";

/// Keeps physical evidence distinct from the authored payload during alias comparison.
pub(crate) fn serialize<S: Serializer>(origins: &Origins, output: S) -> Result<S::Ok, S::Error> {
    output.serialize_newtype_struct(EVIDENCE, origins)
}

const OPTIONS: &str = "/value/options";

pub(crate) fn summary(origins: Origins) -> Origins {
    origins
        .into_iter()
        .filter_map(|(path, origin)| {
            if let Some(suffix) = path.strip_prefix(OPTIONS) {
                Some((format!("/stringOptions{suffix}"), origin))
            } else if path == "/value/type" {
                None
            } else {
                Some((path, origin))
            }
        })
        .collect()
}

pub(crate) fn declaration<'source>(
    fields: &OriginalFlowFields<'_, '_, 'source>,
    property: &StructValue<'source>,
) -> Result<Origins, CatalogError> {
    let mut origins = Origins::from([
        (
            "/variable".to_owned(),
            scalar(fields, property, "missionVariableName")?,
        ),
        (
            "/token".to_owned(),
            scalar(fields, property, "extendedTextToken")?,
        ),
    ]);
    let owner = fields.owner_of(property)?;
    let kind = match fields.field(owner, "value")? {
        Some((_, fact)) if let Value::Struct(value) = fact.value() => {
            let origin = fields.sources().origin(
                &[
                    fact.observe(OriginalValuePart::FieldName, SourceUseRole::Selector)?,
                    fact.observe(OriginalValuePart::ConcreteType, SourceUseRole::Payload)?,
                    fact.observe(OriginalValuePart::ConcreteType, SourceUseRole::Conversion)?,
                ],
                true,
            );
            if matches!(
                PropertyValueKind::read(value.type_name()),
                Some(PropertyValueKind::StringHash)
            ) {
                retain_array(fields, value, "options", OPTIONS, &mut origins)?;
                origins.insert("/value/type".to_owned(), origin.clone());
            }
            origin
        }
        _ => scalar(fields, property, "value")?,
    };
    origins.insert("/valueType".to_owned(), kind);
    Ok(origins)
}

pub(crate) fn string_option<'source>(
    fields: &OriginalFlowFields<'_, '_, 'source>,
    option: &StructValue<'source>,
) -> Result<Origins, CatalogError> {
    let mut origins = Origins::new();
    for (path, name) in [
        ("/value", "value"),
        ("/textId", "textId"),
        ("/weighting", "weighting"),
        ("/debugForceChooseThisOption", "DEBUG_forceChooseThisOption"),
    ] {
        origins.insert(path.to_owned(), scalar(fields, option, name)?);
    }
    retain_array(
        fields,
        option,
        "dependentProperties",
        "/dependentProperties",
        &mut origins,
    )?;
    if let Some(Value::Array(dependencies)) = option.field("dependentProperties") {
        for (index, dependency) in dependencies.iter().enumerate() {
            if let Value::Struct(dependency) = dependency {
                let prefix = format!("/dependentProperties/{index}");
                if matches!(dependency.field("property"), None | Some(Value::Null)) {
                    origins.insert(
                        format!("{prefix}/property"),
                        scalar(fields, dependency, "property")?,
                    );
                }
                retain_array(
                    fields,
                    dependency,
                    "values",
                    &format!("{prefix}/values"),
                    &mut origins,
                )?;
            }
        }
    }
    Ok(origins)
}

/// Array shape and null slots have independent evidence from resolved member fields.
fn retain_array<'source>(
    fields: &OriginalFlowFields<'_, '_, 'source>,
    parent: &StructValue<'source>,
    name: &str,
    path: &str,
    origins: &mut Origins,
) -> Result<(), CatalogError> {
    origins.insert(path.to_owned(), scalar(fields, parent, name)?);
    if let Some(Value::Array(values)) = parent.field(name) {
        for (index, value) in values.iter().enumerate() {
            fields.check_cancel()?;
            if matches!(value, Value::Null) {
                let input = fields
                    .fact(value)?
                    .observe(OriginalValuePart::Value, SourceUseRole::Selector)?;
                origins.insert(
                    format!("{path}/{index}"),
                    fields.sources().origin(&[input], true),
                );
            }
        }
    }
    Ok(())
}

fn scalar<'source>(
    fields: &OriginalFlowFields<'_, '_, 'source>,
    parent: &StructValue<'source>,
    name: &str,
) -> Result<FieldOrigin, CatalogError> {
    let owner = fields.owner_of(parent)?;
    let Some((_, fact)) = fields.field(owner, name)? else {
        return fields.absent(owner);
    };
    let role = match fact.value() {
        Value::Null | Value::Array(_) => SourceUseRole::Selector,
        Value::Error(_) => return Err(ExportAccountingError::ConflictingSourceDatum.into()),
        _ => SourceUseRole::Payload,
    };
    Ok(fields.sources().origin(
        &[
            fact.observe(OriginalValuePart::FieldName, SourceUseRole::Selector)?,
            fact.observe(OriginalValuePart::Value, role)?,
        ],
        true,
    ))
}
