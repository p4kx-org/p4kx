// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::{
    CancelToken, FieldOrigin, Record, RecordTree, SourceUses, SourceValue, SourceValueState,
    SourcedValue,
};

use super::paint_facts::{self, ItemPaintFacts, PaintLabels, read_cell};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_read::original::OriginalFlowFields;
use crate::catalog_v3::catalog_item_components::item_attachment;
use crate::catalog_v3::catalog_item_components::item_definition::ItemAttachmentPresentation;
use crate::catalog_v3::catalog_item_components::selection::ItemSourceSelection;
use crate::guid_text::CatalogGuid;
use crate::paint;
use crate::record_header_field::RecordHeaderField;
use crate::record_observation::RecordObservation;
use crate::template_field_capture::TemplateFieldCapture;
use crate::{CatalogError, ExportAccountingError};

pub(crate) struct PaintInput<'source> {
    pub(crate) guid: SourcedValue<CatalogGuid>,
    pub(crate) appearance: Option<Arc<paint::PaintAppearance>>,
    pub(crate) is_paint: bool,
    pub(crate) failed_input: bool,
    pub(crate) tags: Vec<&'source str>,
    pub(crate) required_tags: Vec<&'source str>,
    pub(crate) origin: FieldOrigin,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum OwnerScope {
    Confirmed,
    Observed,
}

pub(crate) fn read<'source>(
    input: &OriginalCatalogInput<'_, 'source>,
    record: &Record<'source>,
    tree: &RecordTree<'source>,
    owner_scope: OwnerScope,
    cancel: Option<&CancelToken>,
) -> Result<PaintInput<'source>, CatalogError> {
    let scope = input.record_scope(record, tree)?;
    let originals = OriginalFlowFields::read(&scope, cancel)?;
    let admission = RecordObservation::project(input, record)?;
    let capture = TemplateFieldCapture::new(&originals, input, &admission)?;
    let ordinal = input
        .collects_evidence()
        .then(|| ItemSourceSelection::read_attachment(tree, &originals))
        .transpose()?;
    let attachment = item_attachment::read_paint(tree, &originals, input, &capture)?;
    let guid = input.origins().record(record.index()).header_value(
        RecordHeaderField::Guid,
        SourceValue::Present(CatalogGuid(record.guid())),
    )?;
    let Some(ordinal) = ordinal else {
        return values(&originals, guid, attachment.as_ref(), owner_scope);
    };
    let selection =
        SelectedAttachment::new(&ordinal, attachment.as_ref(), |attachment| PaintLabels {
            item_type: &attachment.item_type,
            tags: attachment.tags.as_ref().map(|tags| &tags.tags),
            required_tags: attachment.tags.as_ref().map(|tags| &tags.required),
        });
    let selected_type = selection.labels.map(|labels| labels.item_type);
    let type_complete = selection.complete && selected_type.is_none_or(read_cell);
    let is_paint = (type_complete || owner_scope == OwnerScope::Observed)
        && selected_type
            .and_then(SourcedValue::value)
            .is_some_and(|value| paint::is_paint_type(value));
    let facts = ItemPaintFacts::read(selection.labels.filter(|_| is_paint));
    let complete = type_complete && facts.source_set_complete;
    let operands = if is_paint {
        PaintOperands::Compatibility
    } else {
        PaintOperands::Admission
    };
    let origin = selection.origin(originals.sources(), &guid, operands, complete)?;
    Ok(PaintInput {
        guid,
        appearance: is_paint
            .then(|| paint::PaintAppearance::read(&originals))
            .transpose()?,
        is_paint,
        failed_input: !complete,
        tags: facts.tags,
        required_tags: facts.required_tags,
        origin,
    })
}

fn values<'source>(
    originals: &OriginalFlowFields<'_, '_, 'source>,
    guid: SourcedValue<CatalogGuid>,
    attachment: Option<&SourcedValue<item_attachment::PaintAttachment<'source>>>,
    owner_scope: OwnerScope,
) -> Result<PaintInput<'source>, CatalogError> {
    let selected = item_attachment::first(originals.scope().tree()).map(|(value, _)| value);
    let prefix = originals.component_selection(selected)?;
    let definition = attachment.and_then(SourcedValue::value);
    let tags = definition.and_then(|attachment| attachment.tags.as_ref());
    let failed_input = !prefix.complete
        || attachment.is_some_and(|cell| !paint_facts::readable(cell))
        || definition.is_some_and(|value| !paint_facts::readable(&value.item_type))
        || tags.is_some_and(|tags| {
            !paint_facts::readable(&tags.tags) || !paint_facts::readable(&tags.required)
        });
    let is_paint = tags.is_some() && (prefix.complete || owner_scope == OwnerScope::Observed);
    let tags = tags.filter(|_| is_paint);
    Ok(PaintInput {
        appearance: is_paint
            .then(|| paint::PaintAppearance::read(originals))
            .transpose()?,
        is_paint,
        failed_input,
        tags: paint_facts::words(tags.and_then(|tags| tags.tags.value().copied())),
        required_tags: paint_facts::words(tags.and_then(|tags| tags.required.value().copied())),
        origin: guid.origin().clone(),
        guid,
    })
}

/// Retains the exact Paint operands of the already selected presentation.
pub(super) fn selected_facts<'source>(
    sources: &SourceUses,
    guid: &SourcedValue<CatalogGuid>,
    ordinal: &SourcedValue<u32>,
    attachment: Option<&SourcedValue<Box<ItemAttachmentPresentation<'source>>>>,
) -> Result<ItemPaintFacts<'source>, CatalogError> {
    let selection = SelectedAttachment::new(ordinal, attachment, |attachment| PaintLabels {
        item_type: attachment.item_type(),
        tags: Some(attachment.tags()),
        required_tags: Some(attachment.required_tags()),
    });
    let mut facts = ItemPaintFacts::read(selection.labels);
    facts.source_set_complete &= selection.complete;
    if facts.item_type.is_some_and(paint::is_paint_type) {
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
    ordinal: &'read FieldOrigin,
    attachment: Option<&'read FieldOrigin>,
    labels: Option<PaintLabels<'read, 'source>>,
    complete: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PaintOperands {
    Admission,
    Compatibility,
}

impl<'read, 'source> SelectedAttachment<'read, 'source> {
    fn new<T>(
        ordinal: &'read SourcedValue<u32>,
        attachment: Option<&'read SourcedValue<T>>,
        read_labels: impl FnOnce(&'read T) -> PaintLabels<'read, 'source>,
    ) -> Self {
        Self {
            ordinal: ordinal.origin(),
            attachment: attachment.map(SourcedValue::origin),
            labels: attachment.and_then(SourcedValue::value).map(read_labels),
            complete: read_cell(ordinal)
                && attachment
                    .map_or_else(|| ordinal.state() == SourceValueState::Absent, read_cell),
        }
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
        let labels = self
            .labels
            .filter(|_| operands == PaintOperands::Compatibility);
        let origins = [
            Some(guid.origin()),
            Some(self.ordinal),
            self.attachment,
            self.labels.map(|labels| labels.item_type.origin()),
            labels
                .and_then(|labels| labels.tags)
                .map(SourcedValue::origin),
            labels
                .and_then(|labels| labels.required_tags)
                .map(SourcedValue::origin),
        ];
        Ok(sources.origin_with_origins(origins.into_iter().flatten(), complete)?)
    }
}
