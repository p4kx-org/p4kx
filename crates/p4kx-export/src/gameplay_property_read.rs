// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    CancelToken, DataForge, EvidenceMode, RecordTree, SourceValue, SourcedValue,
};

use crate::CatalogError;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_number_capture::NumberCapture;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_query_session;
use crate::catalog_read::CatalogFields;
use crate::catalog_read::original::OriginalFlowFields;
use crate::catalog_table::CatalogTable;
use crate::catalog_text_contract::PublicNameRef;
use crate::guid_text::CatalogGuid;
use crate::record_observation::RecordObservation;
use crate::resource_value_read;
use crate::source_fields::{FieldCapture, FieldError};
use crate::template_field_capture::TemplateFieldCapture;

use super::contract::{GameplayPropertyDefinition, GameplayPropertyFields};
use super::{overrides, transformation};

const AUTHORED_FIELDS: [&str; 4] = [
    "propertyName",
    "displayTransformation",
    "unitFormat",
    "nameOverrides",
];

pub(crate) struct GameplayPropertyRead<'source> {
    pub(crate) value: GameplayPropertyDefinition<'source>,
    pub(crate) notes: Vec<FieldError>,
}

/// Reads original authored fields before interpreted crafting reduction.
pub(crate) fn read<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<GameplayPropertyRead<'source>, CatalogError> {
    let input = projection.original();
    let scope = input.record_scope(admission.record(), tree)?;
    let numbers = NumberCapture::default();
    let index = tree.record_index();
    let context = projection.origins().record(index).with_cancel(cancel);
    let original;
    let checked_capture;
    let (context, capture): (_, Option<&dyn FieldCapture<'source>>) = if input.collects_evidence() {
        original = OriginalFlowFields::read(&scope, cancel)?;
        checked_capture = TemplateFieldCapture::new(&original, input, admission)?;
        (context.with_numbers(&numbers), Some(&checked_capture))
    } else {
        admission.subject().check_input(input)?;
        catalog_query_session::checkpoint(cancel)?;
        (context.without_read_notes(), None)
    };
    let fields = resource_value_read::fields(scope.tree().root(), "", &context, capture)?;
    let mut notes = Vec::new();
    fields.check_observed(&AUTHORED_FIELDS, &mut notes)?;
    let property_name = name(&fields, "propertyName", index, projection, &mut notes)?;
    let unit_format = name(&fields, "unitFormat", index, projection, &mut notes)?;
    let display_transformation = fields
        .structure("displayTransformation", &mut notes)?
        .try_map(|source| {
            transformation::read(
                source,
                "displayTransformation",
                &context,
                capture,
                &mut notes,
            )
        })?;
    let name_overrides = overrides::read(&fields, index, projection, capture, &mut notes)?;
    Ok(GameplayPropertyRead {
        value: GameplayPropertyDefinition {
            physical_guid: CatalogGuid(tree.guid()),
            physical_path: tree.record_path(),
            numbers: numbers.finish(),
            source: CanonicalRecordHeader::read(tree, projection.origins())?,
            fields: GameplayPropertyFields {
                property_name,
                display_transformation,
                unit_format,
                name_overrides,
            },
        },
        notes,
    })
}

pub(crate) fn name<'source>(
    fields: &CatalogFields<'_, 'source, '_>,
    field: &str,
    record_index: u32,
    projection: &CatalogProjection<'_, 'source>,
    notes: &mut Vec<FieldError>,
) -> Result<SourcedValue<PublicNameRef>, CatalogError> {
    projection.name(
        fields.locale(field, notes)?,
        record_index,
        &fields.field_path(field),
    )
}

/// Binds a concrete-class disposition to the actual original type selector.
pub(crate) fn payload<T>(
    fields: &CatalogFields<'_, '_, '_>,
    value: Option<T>,
    notes: &mut Vec<FieldError>,
) -> Result<SourcedValue<T>, CatalogError> {
    let value = if let Some(value) = value {
        SourceValue::Present(value)
    } else {
        if fields.context().sources().evidence_mode() == EvidenceMode::Checked {
            fields.note_unsupported(notes)?;
        }
        SourceValue::Unsupported
    };
    fields
        .context()
        .selector_with(|| fields.field_path("$type"), value)
}

/// Emits the one canonical source table independently of selected row count.
pub(crate) fn table<Row>(forge: &DataForge<'_>, rows: Vec<Row>) -> CatalogTable<Row> {
    CatalogTable::new(forge, &["CraftingGameplayPropertyDef"], rows)
}

#[cfg(test)]
#[path = "gameplay_property_value_tests.rs"]
mod tests;
