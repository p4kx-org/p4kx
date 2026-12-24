// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    CancelToken, DataForgeError, DataForgeHeaderField, FieldOrigin, Record, RecordTree,
    SourceLocation, SourceUse, SourceUseRole, TreeBuilder, Value,
};

use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::{CatalogRecordCoverage, CatalogRecordSelection};
use crate::catalog_query_session;
use crate::catalog_v3::catalog_item_components::item_attachment;
use crate::entity_selection::{self, Selected};
use crate::item::paint_input::OwnerScope;
use crate::item::{PaintInput, paint_input};
use crate::paint::{self, PaintCandidate};
use crate::record_fields;
use crate::record_header_field::{RecordHeaderField, RecordHeaderInput};
use crate::{CatalogError, ExportAccountingError, Kind};

pub(super) struct Survey<'source> {
    pub(super) candidates: Vec<Owner<'source>>,
    pub(super) origin: FieldOrigin,
    pub(super) records: CatalogRecordCoverage,
    pub(super) failed_inputs: Vec<u32>,
}

pub(super) struct Owner<'source> {
    pub(super) index: u32,
    pub(super) inputs: PaintInput<'source>,
}

impl<'source> Owner<'source> {
    pub(super) fn candidate(&self) -> Result<PaintCandidate<'_, 'source>, CatalogError> {
        Ok(PaintCandidate::from_authored(
            self.index,
            &self.inputs.guid,
            &self.inputs.tags,
            &self.inputs.required_tags,
        )?
        .with_compatibility_origin(&self.inputs.origin)
        .with_appearance(self.inputs.appearance.as_ref()))
    }
}

pub(super) fn read<'source>(
    input: &OriginalCatalogInput<'source, 'source>,
    selection: CatalogRecordSelection,
    scope: OwnerScope,
    cancel: Option<&CancelToken>,
) -> Result<Survey<'source>, CatalogError> {
    let mut records = CatalogRecordCoverage::default();
    let mut candidates = Vec::new();
    let mut failed_inputs = Vec::new();
    let checked = input.collects_evidence();
    let mut origins = inventory(input, selection)?;
    let mut trees = TreeBuilder::new();
    selection.for_each(input.forge(), cancel, |record| {
        catalog_query_session::checkpoint(cancel)?;
        if skip_other_families(selection, record) {
            return Ok(());
        }
        let (selected, header) = admitted(input, record, Kind::Items, &mut records)?;
        if checked {
            origins.push(header);
        }
        if !selected {
            return Ok(());
        }
        let Some(tree) = read_tree(input, &mut trees, record, &mut records)? else {
            return Ok(());
        };
        if !checked && excludes_paint(&tree) {
            return Ok(());
        }
        let inputs = paint_input::read(input, record, &tree, scope, cancel)?;
        if checked {
            if !inputs.origin.source_set_complete() {
                records.incomplete_fields.push(record.index());
            }
            origins.push(inputs.origin.clone());
        } else if inputs.failed_input {
            failed_inputs.push(record.index());
        }
        if inputs.is_paint {
            candidates.push(Owner {
                index: record.index(),
                inputs,
            });
        }
        Ok(())
    })?;
    let uses = &input.origins().uses;
    let origin = if checked {
        uses.origin_with_origins(origins.iter(), super::complete(&records))?
    } else {
        uses.origin(&[], false)
    };
    Ok(Survey {
        candidates,
        origin,
        records,
        failed_inputs,
    })
}

fn skip_other_families(selection: CatalogRecordSelection, record: &Record<'_>) -> bool {
    matches!(selection, CatalogRecordSelection::All)
        && record
            .record_path()
            .is_ok_and(|path| !Kind::Items.matches_record_path(path))
}

fn inventory(
    input: &OriginalCatalogInput<'_, '_>,
    selection: CatalogRecordSelection,
) -> Result<Vec<FieldOrigin>, CatalogError> {
    if !input.collects_evidence() {
        return Ok(Vec::new());
    }
    match selection {
        CatalogRecordSelection::RecordIndex(index) if input.forge().record(index).is_some() => {
            Ok(Vec::new())
        }
        CatalogRecordSelection::RecordIndex(_) => Ok(vec![
            input.origins().uses.origin(&[record_count(input)?], true),
        ]),
        CatalogRecordSelection::All | CatalogRecordSelection::Guid(_) => {
            Ok(vec![record_inventory(input)?])
        }
    }
}

fn excludes_paint(tree: &RecordTree<'_>) -> bool {
    item_attachment::raw_type(tree).is_some_and(|kind| !paint::is_paint_type(kind))
        && !record_fields::elements(Some(tree.root()), "Components")
            .iter()
            .any(|entry| matches!(entry, Value::Error(_)))
}

pub(super) fn read_tree<'source>(
    input: &OriginalCatalogInput<'_, 'source>,
    trees: &mut TreeBuilder<'source>,
    record: &Record<'source>,
    records: &mut CatalogRecordCoverage,
) -> Result<Option<RecordTree<'source>>, CatalogError> {
    match trees.build(record) {
        Ok(tree) => {
            if !input.collects_evidence() {
                input.record_scope(record, &tree)?;
            }
            Ok(Some(tree))
        }
        Err(DataForgeError::ObservationStopped) => Err(CatalogError::Cancelled),
        Err(_) => {
            if !input.collects_evidence() {
                input
                    .record_context(record)?
                    .observe("", SourceUseRole::Attempted)?;
            }
            records.unreadable_bodies.push(record.index());
            Ok(None)
        }
    }
}

pub(super) fn admitted(
    input: &OriginalCatalogInput<'_, '_>,
    record: &Record<'_>,
    kind: Kind,
    records: &mut CatalogRecordCoverage,
) -> Result<(bool, FieldOrigin), CatalogError> {
    let origin = input.record_context(record)?;
    let mut selected_fields = Vec::new();
    let selected = entity_selection::select_family_observed(record, kind, |field, role| {
        if input.collects_evidence() || role == SourceUseRole::Attempted {
            selected_fields.push((field, role));
        }
    });
    let mut uses = Vec::new();
    for (field, role) in selected_fields {
        origin.append_header_input(field, role, &mut uses)?;
    }
    if input.collects_evidence() {
        origin.append_header_input(
            RecordHeaderInput::Field(RecordHeaderField::Guid),
            SourceUseRole::Selector,
            &mut uses,
        )?;
    }
    let header = input.origins().uses.origin(&uses, selected.is_ok());
    let admitted = match selected {
        Ok(Some(Selected::Entity(actual))) if actual == kind => true,
        Ok(Some(Selected::Leftover(actual))) if actual == kind => {
            records.skipped_leftovers += 1;
            false
        }
        Err(_) => {
            records.unreadable_headers.push(record.index());
            false
        }
        _ => false,
    };
    Ok((admitted, header))
}

pub(super) fn record_inventory(
    input: &OriginalCatalogInput<'_, '_>,
) -> Result<FieldOrigin, CatalogError> {
    let forge = input.forge();
    let origins = input.origins();
    let mut uses = vec![record_count(input)?];
    if forge.record_count() != 0 {
        let table = forge
            .record_table_span()
            .ok_or(ExportAccountingError::MissingFieldInspection)?;
        uses.push(span(input, "dataforgeRecordTable", "fileName", table)?);
    }
    if let Some(text) = forge.text_table_span() {
        uses.push(span(input, "dataforgeTextTable", "fileName", text)?);
    }
    Ok(origins.uses.origin(&uses, true))
}

fn record_count(input: &OriginalCatalogInput<'_, '_>) -> Result<SourceUse, CatalogError> {
    span(
        input,
        "dataforgeHeader",
        "recordCount",
        DataForgeHeaderField::RecordCount.byte_span(),
    )
}

fn span(
    input: &OriginalCatalogInput<'_, '_>,
    namespace: &str,
    field: &str,
    range: std::ops::Range<u64>,
) -> Result<SourceUse, CatalogError> {
    Ok(input.origins().dataforge.at(
        SourceLocation::Subresource {
            namespace: namespace.to_owned(),
            indices: vec![range.start, range.end],
            field: field.to_owned(),
        },
        SourceUseRole::Selector,
    )?)
}
