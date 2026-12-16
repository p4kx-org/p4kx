// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::{DataType, SourceUseRole, SourceValue, SourcedValue, StructValue, Value};
use schemars::JsonSchema;
use serde::Serialize;

use crate::CatalogError;
use crate::catalog_read::original::{OriginalFlowFields, OriginalValuePart};
use crate::catalog_v3::catalog_item_components::item_attachment;
use crate::guid_text::CatalogGuid;
use crate::record_fields;
use crate::schema_fields;

const GEOMETRY_COMPONENT: &str = "SGeometryResourceParams";

/// Original visual references of one Paint item, independent of vehicle compatibility.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = schema_fields::every_field_required)]
#[non_exhaustive]
pub struct PaintAppearance {
    /// Authored `AttachDef.Manufacturer` reference, absent when the field is not declared.
    pub logo_guid: Option<SourcedValue<CatalogGuid>>,
    /// Geometry palette references in component and depth-first node order.
    pub palette_slots: Vec<PaintPaletteSlot>,
}

/// One authored geometry palette occurrence, even when other slots use the same GUID.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = schema_fields::every_field_required)]
#[non_exhaustive]
pub struct PaintPaletteSlot {
    /// Zero-based index in the Paint's `Components` array.
    pub component_index: usize,
    /// Zero-based indices through `SubGeometry` arrays, empty for the root node.
    pub sub_geometry_indices: Vec<usize>,
    /// Original geometry node tags before any splitting or case folding.
    pub tags: Option<SourcedValue<String>>,
    /// Original geometry slot label.
    pub slot: Option<SourcedValue<String>>,
    /// The non-null palette reference, including its authored GUID for a missing target.
    pub palette_guid: SourcedValue<CatalogGuid>,
}

impl PaintAppearance {
    pub(crate) fn read(fields: &OriginalFlowFields<'_, '_, '_>) -> Result<Arc<Self>, CatalogError> {
        let tree = fields.scope().tree();
        let manufacturer =
            item_attachment::fields(tree).and_then(|owner| owner.field("Manufacturer"));
        let logo_guid = manufacturer
            .map(|value| reference(fields, value))
            .transpose()?;
        let mut palette_slots = Vec::new();
        let components = record_fields::elements(Some(tree.root()), "Components");
        for (index, component) in components.iter().enumerate() {
            fields.check_cancel()?;
            let Value::Struct(component) = component else {
                continue;
            };
            if component.type_name() == GEOMETRY_COMPONENT
                && let Some(root) = record_fields::structure(Some(component), "Geometry")
            {
                collect_slots(fields, index, root, &mut Vec::new(), &mut palette_slots)?;
            }
        }
        Ok(Arc::new(Self {
            logo_guid,
            palette_slots,
        }))
    }
}

fn collect_slots(
    fields: &OriginalFlowFields<'_, '_, '_>,
    component_index: usize,
    node: &StructValue<'_>,
    path: &mut Vec<usize>,
    slots: &mut Vec<PaintPaletteSlot>,
) -> Result<(), CatalogError> {
    fields.check_cancel()?;
    if let Some(data) = record_fields::structure(Some(node), "Geometry")
        && let Some(palette) = record_fields::structure(Some(data), "Palette")
        && let Some(root) = palette.field("RootRecord")
        && !matches!(root, Value::Null)
    {
        slots.push(PaintPaletteSlot {
            component_index,
            sub_geometry_indices: path.clone(),
            tags: label(fields, node.field("Tags"))?,
            slot: label(fields, data.field("Slot"))?,
            palette_guid: reference(fields, root)?,
        });
    }
    let children = record_fields::elements(Some(node), "SubGeometry");
    for (index, child) in children.iter().enumerate() {
        if let Value::Struct(child) = child {
            path.push(index);
            collect_slots(fields, component_index, child, path, slots)?;
            path.pop();
        }
    }
    Ok(())
}

fn label(
    fields: &OriginalFlowFields<'_, '_, '_>,
    value: Option<&Value<'_>>,
) -> Result<Option<SourcedValue<String>>, CatalogError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let text = match value {
        Value::String(value) | Value::Enum(value) => SourceValue::Present((*value).to_owned()),
        Value::Null => SourceValue::Null,
        Value::Error(_) => SourceValue::Unreadable,
        _ => SourceValue::Invalid,
    };
    let observed =
        fields
            .fact(value)?
            .bind(OriginalValuePart::Value, text, SourceUseRole::Payload, true)?;
    Ok(Some(observed.into_cell(fields.sources())))
}

fn reference(
    fields: &OriginalFlowFields<'_, '_, '_>,
    value: &Value<'_>,
) -> Result<SourcedValue<CatalogGuid>, CatalogError> {
    let fact = fields.fact(value)?;
    if fact.field().storage().data_type() == DataType::Reference {
        let guid = match value {
            Value::Reference(reference) if reference.location().is_none() => {
                Some(fact.reference_observation()?.guid()?)
            }
            _ => fact.dangling_guid(SourceUseRole::Payload)?,
        };
        if let Some(guid) = guid {
            return Ok(guid.map(CatalogGuid)?.into_cell(fields.sources()));
        }
    }
    let state = match value {
        Value::Null => SourceValue::Null,
        Value::Error(_) => SourceValue::Unreadable,
        _ => SourceValue::Invalid,
    };
    Ok(fact
        .bind(
            OriginalValuePart::Value,
            state,
            SourceUseRole::Payload,
            true,
        )?
        .into_cell(fields.sources()))
}
