// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{DataForge, DataType, RecordTree, StructValue, Value};

use super::PURCHASABLE;
use crate::catalog_v3::catalog_item_components::item_attachment;
use crate::record_fields;
use crate::resource_number::ResourceNumber;

/// Scalar part fields from a directly declared attachment or a purchase component.
pub(crate) struct PartFields<'source> {
    pub(crate) name: Option<&'source str>,
    pub(crate) item_type: Option<&'source str>,
    pub(crate) item_subtype: Option<&'source str>,
    pub(crate) size: Option<ResourceNumber>,
    pub(crate) grade: Option<ResourceNumber>,
    pub(crate) tags: Option<&'source str>,
    pub(crate) required_tags: Option<&'source str>,
}

impl<'source> PartFields<'source> {
    /// Defers derived pointers and ambiguous declarations to the full decoder.
    pub(crate) fn read(forge: &DataForge<'_>, tree: &RecordTree<'source>) -> Option<Self> {
        let (fields, name) = if let Some((_, component)) = item_attachment::first(tree) {
            let fields = owned(component, item_attachment::DEFINITION).ok()?;
            let localization = match fields {
                Some(definition) => owned(definition, "Localization").ok()?,
                None => None,
            };
            (fields, locale(localization, "Name").ok()?)
        } else {
            let component = record_fields::component(tree, PURCHASABLE);
            (None, locale(component, "displayName").ok()?)
        };
        let number = |name| match fields.and_then(|fields| fields.field(name)) {
            Some(Value::Error(_)) => Err(NeedsDeclaration),
            value => Ok(value.and_then(ResourceNumber::read)),
        };
        let label = |name| fields.map_or(Ok(None), |fields| read_label(forge, fields, name));
        Some(Self {
            name,
            item_type: label(item_attachment::TYPE).ok()?,
            item_subtype: label("SubType").ok()?,
            size: number("Size").ok()?,
            grade: number("Grade").ok()?,
            tags: label("Tags").ok()?,
            required_tags: label("RequiredTags").ok()?,
        })
    }
}

#[derive(Clone, Copy)]
struct NeedsDeclaration;

fn owned<'tree, 'source>(
    parent: &'tree StructValue<'source>,
    name: &str,
) -> Result<Option<&'tree StructValue<'source>>, NeedsDeclaration> {
    let Some(field) = parent.fields().iter().find(|field| field.name() == name) else {
        return Ok(None);
    };
    let storage = field.storage();
    match field.value() {
        Value::Struct(inner)
            if matches!(
                storage.data_type(),
                DataType::Class | DataType::StrongPointer
            ) && !storage.is_array()
                && inner.struct_index() == u32::from(storage.target()) =>
        {
            Ok(Some(inner))
        }
        Value::Null => Ok(None),
        _ => Err(NeedsDeclaration),
    }
}

fn read_label<'source>(
    forge: &DataForge<'_>,
    parent: &StructValue<'source>,
    name: &str,
) -> Result<Option<&'source str>, NeedsDeclaration> {
    let Some(field) = parent.fields().iter().find(|field| field.name() == name) else {
        return Ok(None);
    };
    match field.value() {
        Value::String(value) => Ok(Some(value)),
        Value::Enum(value) => {
            let target = usize::from(field.storage().target());
            let declaration = forge.enums().nth(target).ok_or(NeedsDeclaration)?;
            declaration.name().map_err(|_| NeedsDeclaration)?;
            Ok(Some(value))
        }
        Value::Null => Ok(None),
        _ => Err(NeedsDeclaration),
    }
}

fn locale<'source>(
    parent: Option<&StructValue<'source>>,
    name: &str,
) -> Result<Option<&'source str>, NeedsDeclaration> {
    match parent.and_then(|value| value.field(name)) {
        Some(Value::Locale(key)) => Ok(Some(key)),
        Some(Value::Error(_)) => Err(NeedsDeclaration),
        _ => Ok(None),
    }
}
