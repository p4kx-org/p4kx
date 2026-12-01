// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{FieldOrigin, SourceUses, SourceValueState, SourcedValue};

use super::inputs::selected_attachment;
use super::paint_facts::{ItemPaintFacts, read_cell};
use crate::catalog_read::original::OriginalFlowFields;
use crate::catalog_v3::catalog_item_components::item_definition::{
    ItemAttachmentPresentation, ItemDefinition,
};
use crate::catalog_v3::catalog_item_components::selection::ItemSourceSelection;
use crate::guid_text::CatalogGuid;
use crate::{CatalogError, ExportAccountingError};

pub(crate) struct PaintInput<'source> {
    pub(crate) guid: SourcedValue<CatalogGuid>,
    pub(crate) is_paint: bool,
    pub(crate) tags: Vec<&'source str>,
    pub(crate) required_tags: Vec<&'source str>,
    pub(crate) origin: FieldOrigin,
}

pub(crate) fn read<'source>(
    definition: &ItemDefinition<'source>,
    originals: &OriginalFlowFields<'_, '_, 'source>,
    tree: &p4kx_extraction::RecordTree<'source>,
) -> Result<PaintInput<'source>, CatalogError> {
    let attachment_ordinal = ItemSourceSelection::read_attachment(tree, originals)?;
    let attachment = selected_attachment(definition, &attachment_ordinal)?;
    let guid = &definition.source().guid;
    let selection = SelectedAttachment {
        ordinal: &attachment_ordinal,
        attachment,
    };
    let selected_type = selection
        .presentation()
        .map(ItemAttachmentPresentation::item_type);
    let type_complete = selection.complete() && selected_type.is_none_or(read_cell);
    let is_paint = type_complete
        && selected_type
            .and_then(SourcedValue::value)
            .is_some_and(|value| crate::paint::is_paint_type(value));
    let facts = ItemPaintFacts::read(selection.presentation().filter(|_| is_paint));
    let complete = type_complete && facts.source_set_complete;
    let operands = if is_paint {
        PaintOperands::Compatibility
    } else {
        PaintOperands::Admission
    };
    Ok(PaintInput {
        guid: guid.clone(),
        is_paint,
        tags: facts.tags,
        required_tags: facts.required_tags,
        origin: selection.origin(originals.sources(), guid, operands, complete)?,
    })
}

/// Retains the exact Paint operands of the already selected presentation.
pub(super) fn selected_facts<'source>(
    sources: &SourceUses,
    guid: &SourcedValue<CatalogGuid>,
    ordinal: &SourcedValue<u32>,
    attachment: Option<&SourcedValue<Box<ItemAttachmentPresentation<'source>>>>,
) -> Result<ItemPaintFacts<'source>, CatalogError> {
    let selection = SelectedAttachment {
        ordinal,
        attachment,
    };
    let mut facts = ItemPaintFacts::read(selection.presentation());
    facts.source_set_complete &= selection.complete();
    if facts.item_type.is_some_and(crate::paint::is_paint_type) {
        facts.original = Some(selection.origin(
            sources,
            guid,
            PaintOperands::Compatibility,
            facts.source_set_complete,
        )?);
    }
    Ok(facts)
}

struct SelectedAttachment<'read, 'source> {
    ordinal: &'read SourcedValue<u32>,
    attachment: Option<&'read SourcedValue<Box<ItemAttachmentPresentation<'source>>>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PaintOperands {
    Admission,
    Compatibility,
}

impl<'read, 'source> SelectedAttachment<'read, 'source> {
    fn presentation(&self) -> Option<&'read ItemAttachmentPresentation<'source>> {
        self.attachment
            .and_then(SourcedValue::value)
            .map(AsRef::as_ref)
    }

    fn complete(&self) -> bool {
        read_cell(self.ordinal)
            && self.attachment.map_or_else(
                || self.ordinal.state() == SourceValueState::Absent,
                read_cell,
            )
    }

    fn origin(
        &self,
        sources: &SourceUses,
        guid: &SourcedValue<CatalogGuid>,
        operands: PaintOperands,
        complete: bool,
    ) -> Result<FieldOrigin, CatalogError> {
        guid.value()
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let presentation = self.presentation();
        let tags = presentation.filter(|_| operands == PaintOperands::Compatibility);
        let origins = [
            Some(guid.origin()),
            Some(self.ordinal.origin()),
            self.attachment.map(SourcedValue::origin),
            presentation.map(|value| value.item_type().origin()),
            tags.map(|value| value.tags().origin()),
            tags.map(|value| value.required_tags().origin()),
        ];
        Ok(sources.origin_with_origins(origins.into_iter().flatten(), complete)?)
    }
}
