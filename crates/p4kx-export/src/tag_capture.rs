// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::{
    CancelToken, DataForge, DataForgeError, Guid, Record, RecordTree, TAG_DATABASE_TYPE,
    TagBuildEvent, TagPathIncoming, TagRelationIssue, TagTree,
};

use self::values::TagValues;
use super::contract::{TagDefinition, TagRoots, TagRows};
use super::declaration::{self, Declaration};
use super::diagnostics;
use super::path_capture::{ChosenPath, NameEvidence, PathCapture};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_read::original::TagRelationReceipts;
use crate::export_diagnostic::ExportSourceRole;
use crate::export_ledger::{ExportLedger, SourceDisposition};
use crate::export_tag_read::Capture as DependencyCapture;
use crate::health_diagnostic_observation::ExampleObservation;
use crate::record_observation::RecordObservation;
use crate::{CatalogError, CatalogReadFailure, Kind};

#[path = "captured_tags.rs"]
mod captured;
#[path = "tag_value_paths.rs"]
mod values;

pub use captured::OriginalTagPath;
pub(crate) use captured::{
    CapturedTagTree, CapturedTags, ContextualTagPath, TagDatum, TagNameSelector, TagPathLookup,
    TagPathMeaning,
};

pub(crate) struct TagRead<'context, 'source> {
    pub(crate) rows: TagRows<'source>,
    pub(crate) context: CapturedTags<'context, 'source>,
    pub(crate) dependencies: Option<TagDependencies<'source>>,
    pub(crate) paint_dependencies: Option<TagDependencies<'source>>,
    pub(crate) ledger: ExportLedger,
    pub(crate) failures: Vec<CatalogReadFailure<'source>>,
}

pub(crate) struct TagContextRead<'context, 'source> {
    pub(crate) context: CapturedTags<'context, 'source>,
    pub(crate) failures: Vec<CatalogReadFailure<'source>>,
}

/// The original dependency observations from the same Tag build.
pub(crate) struct TagDependencies<'source> {
    pub(crate) tree: CapturedTagTree,
    pub(crate) failures: Vec<CatalogReadFailure<'source>>,
    pub(crate) ledger: ExportLedger,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct TagConsumers {
    pub(crate) contracts: bool,
    pub(crate) paints: bool,
}

struct Capture<'context, 'source, 'cancel> {
    input: &'context OriginalCatalogInput<'context, 'source>,
    cancel: Option<&'cancel CancelToken>,
    rows: Option<TagRows<'source>>,
    paths: PathCapture,
    values: TagValues,
    relations: TagRelationReceipts,
    names: BTreeMap<u32, NameEvidence>,
    ledger: ExportLedger,
    failures: Vec<CatalogReadFailure<'source>>,
}

pub(crate) fn read<'context, 'source>(
    forge: &'source DataForge<'source>,
    input: &'context OriginalCatalogInput<'context, 'source>,
    cancel: Option<&CancelToken>,
    consumers: TagConsumers,
) -> Result<TagRead<'context, 'source>, CatalogError> {
    let mut dependencies = [
        consumers
            .contracts
            .then(|| DependencyCapture::new(Kind::Contracts, Some(input))),
        consumers
            .paints
            .then(|| DependencyCapture::new(Kind::Paints, Some(input))),
    ];
    let (mut capture, context) = capture(
        forge,
        input,
        cancel,
        Some(TagRows::default()),
        &mut dependencies.each_mut().map(Option::as_mut),
    )?;
    let mut rows = capture
        .rows
        .take()
        .ok_or(crate::ExportAccountingError::ConflictingTagTrace)?;
    finish_rows(&mut rows, &context, cancel)?;
    capture.ledger.inventory(Kind::Tags);
    let [dependencies, paint_dependencies] = dependencies
        .map(|dependency| dependency.map(|capture| TagDependencies::finish(&context, capture)));
    Ok(TagRead {
        dependencies,
        paint_dependencies,
        context,
        rows,
        ledger: capture.ledger,
        failures: capture.failures,
    })
}

impl<'source> TagDependencies<'source> {
    fn finish(
        context: &CapturedTags<'_, 'source>,
        capture: DependencyCapture<'_, 'source>,
    ) -> Self {
        let (failures, ledger) = capture.finish();
        Self {
            tree: context.tree_owner(),
            failures,
            ledger,
        }
    }
}

pub(crate) fn read_contract_context<'context, 'source>(
    forge: &'source DataForge<'source>,
    input: &'context OriginalCatalogInput<'context, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<(CapturedTags<'context, 'source>, TagDependencies<'source>), CatalogError> {
    let mut dependency = DependencyCapture::new(Kind::Contracts, Some(input));
    let (_, context) = capture(forge, input, cancel, None, &mut [Some(&mut dependency)])?;
    let tags = TagDependencies::finish(&context, dependency);
    Ok((context, tags))
}

pub(crate) fn read_context<'context, 'source>(
    forge: &'source DataForge<'source>,
    input: &'context OriginalCatalogInput<'context, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<TagContextRead<'context, 'source>, CatalogError> {
    let (capture, context) = capture(forge, input, cancel, None, &mut [])?;
    Ok(TagContextRead {
        context,
        failures: capture.failures,
    })
}

fn capture<'context, 'source, 'cancel>(
    forge: &'source DataForge<'source>,
    input: &'context OriginalCatalogInput<'context, 'source>,
    cancel: Option<&'cancel CancelToken>,
    rows: Option<TagRows<'source>>,
    dependencies: &mut [Option<&mut DependencyCapture<'_, 'source>>],
) -> Result<
    (
        Capture<'context, 'source, 'cancel>,
        CapturedTags<'context, 'source>,
    ),
    CatalogError,
> {
    input.check_forge(forge)?;
    let mut capture = Capture {
        input,
        cancel,
        rows,
        paths: PathCapture::default(),
        values: TagValues::default(),
        relations: TagRelationReceipts::default(),
        names: BTreeMap::new(),
        ledger: ExportLedger::default(),
        failures: Vec::new(),
    };
    let tree = TagTree::build_observed(
        forge,
        &|| cancel.is_some_and(CancelToken::is_cancelled),
        &mut |event| capture.event(&event, dependencies),
    )?
    .ok_or(CatalogError::Cancelled)?;
    drop(std::mem::take(&mut capture.relations));
    drop(std::mem::take(&mut capture.names));
    let paths = std::mem::take(&mut capture.paths);
    let context = CapturedTags::finish(
        input,
        tree,
        paths,
        std::mem::take(&mut capture.values).unreadable,
        capture.failures.is_empty(),
        cancel,
    )?;
    Ok((capture, context))
}

fn finish_rows(
    rows: &mut TagRows<'_>,
    context: &CapturedTags<'_, '_>,
    cancel: Option<&CancelToken>,
) -> Result<(), CatalogError> {
    rows.paths = context.path_rows(cancel)?;
    rows.definitions.sort_by_key(TagDefinition::order_key);
    rows.roots.sort_by_key(TagRoots::order_key);
    Ok(())
}

impl<'source> Capture<'_, 'source, '_> {
    fn event(
        &mut self,
        event: &TagBuildEvent<'_, 'source>,
        dependencies: &mut [Option<&mut DependencyCapture<'_, 'source>>],
    ) -> Result<(), CatalogError> {
        if self.cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(CatalogError::Cancelled);
        }
        if self.value_event(event, dependencies)? {
            return Ok(());
        }
        match event {
            TagBuildEvent::CanonicalRead { record, outcome } => self.canonical(record, *outcome)?,
            TagBuildEvent::MetadataFailed { record, error } => {
                self.failed(record, error, ExportSourceRole::SelectionCandidate)?;
            }
            TagBuildEvent::PathChosen {
                record,
                position,
                parent_position,
                incoming,
                depth,
                listed,
                ..
            } => {
                let name = self
                    .names
                    .remove(&record.index())
                    .ok_or(crate::export_ledger::ExportAccountingError::ConflictingTagTrace)?;
                self.paths.chosen(
                    self.input,
                    &ChosenPath {
                        record,
                        position: *position,
                        parent_position: *parent_position,
                        incoming: *incoming,
                        depth: *depth,
                        listed: *listed,
                        name,
                    },
                )?;
            }
            TagBuildEvent::RelationSkipped {
                incoming,
                target,
                reason,
            } => {
                return self.skipped_relation(*incoming, *target, *reason, dependencies);
            }
            TagBuildEvent::DuplicateSkipped { record } => {
                if self.rows.is_some() {
                    let admission = RecordObservation::capture(self.input, record)?;
                    diagnostics::duplicate(self.input, &mut self.ledger, &admission)?;
                }
            }
            TagBuildEvent::Projected { .. } => {}
            TagBuildEvent::Cancelled => return Err(CatalogError::Cancelled),
        }
        for dependency in dependencies.iter_mut().flatten() {
            dependency.event(event)?;
        }
        Ok(())
    }

    fn skipped_relation(
        &mut self,
        incoming: TagPathIncoming<'_, 'source>,
        target: Option<Guid>,
        reason: TagRelationIssue,
        dependencies: &mut [Option<&mut DependencyCapture<'_, 'source>>],
    ) -> Result<(), CatalogError> {
        let admission = RecordObservation::capture(self.input, incoming.record())?;
        let body = self
            .relations
            .take(self.input, admission.subject(), incoming, target)?;
        if self.rows.is_none() && dependencies.iter().all(Option::is_none) {
            return Ok(());
        }
        let (field, source_type, target_guid) = body.description()?;
        let example = ExampleObservation::captured(
            admission.subject().clone(),
            field.as_deref(),
            source_type.as_deref(),
            target_guid,
            body,
        )?;
        for dependency in dependencies.iter_mut().flatten() {
            dependency.relation(reason, example.clone());
        }
        if self.rows.is_some() {
            diagnostics::relation(&mut self.ledger, &admission, reason, example);
        }
        Ok(())
    }

    fn canonical(
        &mut self,
        record: &Record<'source>,
        outcome: Result<&RecordTree<'source>, &DataForgeError>,
    ) -> Result<(), CatalogError> {
        let admission = RecordObservation::capture(self.input, record)?;
        let role = if record
            .type_name()
            .is_ok_and(|name| name == TAG_DATABASE_TYPE)
        {
            ExportSourceRole::Dependency
        } else {
            ExportSourceRole::Selected
        };
        let tree = match outcome {
            Ok(tree) => tree,
            Err(error) => {
                self.failed(record, error, role)?;
                return Ok(());
            }
        };
        let Some(rows) = &mut self.rows else {
            return self.path_declaration(tree, &admission);
        };
        self.ledger
            .merge(crate::export_field_walk::inspect_observed(
                Some(self.input),
                tree,
                &admission,
                Some(Kind::Tags),
                role,
                self.cancel,
            )?);
        let projected = declaration::read_declaration(
            tree,
            self.input,
            &admission,
            Some(&mut self.relations),
            self.cancel,
        )?;
        if let Some(name) = projected.path_name {
            self.names.insert(record.index(), name);
        }
        match projected.row {
            Declaration::Definition(row) => rows.definitions.push(row),
            Declaration::Roots(row) => rows.roots.push(row),
        }
        crate::source_projection_notes::record(
            Kind::Tags,
            role,
            &admission,
            tree,
            projected.notes,
            &mut self.ledger,
        )?;
        self.ledger.observe(admission.source(
            Some(Kind::Tags),
            role,
            SourceDisposition::Projected,
        )?);
        Ok(())
    }

    fn path_declaration(
        &mut self,
        tree: &RecordTree<'source>,
        admission: &RecordObservation<'_, 'source>,
    ) -> Result<(), CatalogError> {
        if let Some(name) = declaration::read_path_name(
            tree,
            self.input,
            admission,
            &mut self.relations,
            self.cancel,
        )? {
            self.names.insert(tree.record_index(), name);
        }
        Ok(())
    }

    fn failed(
        &mut self,
        record: &Record<'source>,
        error: &DataForgeError,
        role: ExportSourceRole,
    ) -> Result<(), CatalogError> {
        let admission = RecordObservation::capture(self.input, record)?;
        self.ledger.observe(
            admission
                .source(Some(Kind::Tags), role, SourceDisposition::ReadFailed)?
                .diagnosed(crate::export_source_failure::diagnosis(error)),
        );
        self.failures.push(CatalogReadFailure::of(record, error));
        Ok(())
    }
}

#[path = "location_tag_context.rs"]
mod location;

#[cfg(test)]
#[path = "tag_capture_tests.rs"]
mod tests;
