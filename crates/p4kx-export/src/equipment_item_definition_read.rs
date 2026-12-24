// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;

use p4kx_extraction::{CancelToken, RecordTree, SourceValue, SourceValueState};

use super::Observed;
use super::item_attachment::{self, AttachmentDefinition};
use super::item_definition::{
    self, DefinitionFields, ItemDefinition, WeaponAttachment, WeaponAttachmentMotion,
};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_read::original::OriginalFlowFields;
use crate::catalog_read::scoped_source_read::ScopedSourceRead;
use crate::record_header_field::RecordHeaderField;
use crate::record_observation::RecordObservation;
use crate::template_field_capture::TemplateFieldCapture;

/// Reads the original attachment fields used by the animation join in component order.
pub(crate) fn weapon_values<'source>(
    tree: &RecordTree<'source>,
    input: &OriginalCatalogInput<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<Vec<WeaponAttachment<'source>>, CatalogError> {
    let scope = input.record_scope(admission.record(), tree)?;
    let originals = OriginalFlowFields::read(&scope, cancel)?;
    let capture = TemplateFieldCapture::new(&originals, input, admission)?;
    let numbers = RefCell::new(Vec::new());
    let mut notes = Vec::new();
    let context = input.origins().record(tree.record_index());
    let attachments = item_definition::read_components(&originals, |fact| {
        let component = Observed::new(&originals, input, fact, &capture, &numbers);
        if component.source_type()? != item_attachment::COMPONENT {
            return Ok(None);
        }
        let attachment = AttachmentDefinition::read(component, &mut notes, |definition, notes| {
            let item_type = definition.item_type(notes)?;
            if !WeaponAttachmentMotion::accepts(&item_type) {
                return Ok(None);
            }
            Ok(Some(WeaponAttachment {
                record: context.header_selector(
                    RecordHeaderField::RecordIndex,
                    SourceValue::Present(tree.record_index()),
                )?,
                slot: component.array_ordinal()?,
                item_type,
                tags: definition.tags(notes)?,
            }))
        })?;
        Ok(attachment.into_value().flatten())
    })?;
    Ok(attachments.into_value().unwrap_or_default())
}

pub(crate) fn read<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    fields: DefinitionFields,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<ItemDefinition<'source>>, CatalogError> {
    let read = with_definition(tree, projection, admission, fields, cancel, |_, _| Ok(()))?;
    Ok(read.map(|(definition, ())| definition))
}

pub(crate) fn with_definition<'source, T>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    fields: DefinitionFields,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(
        &ItemDefinition<'source>,
        &OriginalFlowFields<'_, '_, 'source>,
    ) -> Result<T, CatalogError>,
) -> Result<ScopedSourceRead<(ItemDefinition<'source>, T)>, CatalogError> {
    let input = projection.original();
    let scope = input.record_scope(admission.record(), tree)?;
    let originals = OriginalFlowFields::read(&scope, cancel)?;
    let capture = TemplateFieldCapture::new(&originals, input, admission)?;
    let numbers = RefCell::new(Vec::new());
    let mut notes = Vec::new();
    let row = ItemDefinition::read(
        tree, &originals, &capture, projection, &numbers, &mut notes, fields,
    )?;
    let components = row.components();
    let selection_complete = input.collects_evidence()
        && matches!(
            components.state(),
            SourceValueState::Present | SourceValueState::Absent
        )
        && components.origin().source_set_complete();
    let projected = inspect(&row, &originals)?;
    Ok(ScopedSourceRead {
        value: (row, projected),
        notes,
        selection_complete,
    })
}
