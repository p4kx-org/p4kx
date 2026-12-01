// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_assembly::{self, ArchiveFiles, LoadoutError, PaintTagIndex};
use p4kx_extraction::{
    Archive, CancelToken, DataForgeError, FieldOrigin, Record, RecordTree, TreeBuilder,
};

use super::super::EquipmentDependencyCoverage;
use super::{owners, record_inputs};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::CatalogRecordCoverage;
use crate::catalog_query_session::checkpoint;
use crate::catalog_read::original::OriginalFlowFields;
use crate::catalog_v3::tag_catalog::{self, CapturedTags};
use crate::export_ledger::ExportLedger;
use crate::loadout::ledger::{Capture, PaintSurveyMode, PaintVehicleRead};
use crate::paint::{
    PaintCandidate, PaintLink, PaintRequirements, ProjectedPaint, ShipPaintMatches,
};
use crate::paint_port::VehicleFacts;
use crate::record_header_field::RecordHeaderField;
use crate::selection::{self, Exosuit};
use crate::{CatalogError, Kind};

#[path = "paint_compatibility_projection.rs"]
mod projection;

/// Admitted port and Tag observations shared across physical Paint owners.
pub(crate) struct ObservedPaintFleet<'source> {
    vehicles: Vec<VehicleFacts>,
    tags: CapturedTags<'source, 'source>,
    pub(crate) complete: bool,
    pub(super) records: CatalogRecordCoverage,
    pub(super) dependencies: EquipmentDependencyCoverage,
    pub(super) tag_inputs: FieldOrigin,
}

impl<'source> ObservedPaintFleet<'source> {
    pub(crate) fn read(
        archive: &'source Archive,
        input: &'source OriginalCatalogInput<'source, 'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, CatalogError> {
        let tag_catalog::TagContextRead {
            context: tags,
            failures,
        } = tag_catalog::read_context(input.forge(), input, cancel)?;
        let tag_scope = tags.paint_scope()?;
        let tag_inputs = input
            .origins()
            .uses
            .origin_with_origins([&tag_scope], failures.is_empty())?;
        let fleet = read(archive, input, cancel, Mode::Observed)?;
        let complete = super::complete(&fleet.records)
            && fleet.dependencies.is_complete()
            && fleet.origins.iter().all(FieldOrigin::source_set_complete)
            && tag_inputs.source_set_complete();
        Ok(Self {
            vehicles: fleet.vehicles,
            tags,
            complete,
            records: fleet.records,
            dependencies: fleet.dependencies,
            tag_inputs,
        })
    }

    /// Projects one canonical Paint row at a time in the caller's physical owner order.
    pub(crate) fn visit<E: From<CatalogError>>(
        &self,
        candidates: &[PaintCandidate<'_, '_>],
        cancel: Option<&CancelToken>,
        mut visit: impl FnMut(u32, &ProjectedPaint) -> Result<(), E>,
    ) -> Result<(), E> {
        checkpoint(cancel)?;
        let index = PaintTagIndex::new(self.tags.tree());
        let matches = ShipPaintMatches::read(&self.vehicles).map_err(CatalogError::from)?;
        for candidate in candidates {
            let projected = candidate.project_canonical(
                &matches,
                &index,
                &self.tags,
                &self.vehicles,
                cancel,
            )?;
            visit(candidate.record_index(), &projected)?;
        }
        checkpoint(cancel).map_err(Into::into)
    }
}

pub(super) struct Fleet {
    pub(super) links: Vec<PaintLink>,
    pub(super) vehicles: Vec<VehicleFacts>,
    pub(super) records: CatalogRecordCoverage,
    pub(super) dependencies: EquipmentDependencyCoverage,
    pub(super) origins: Vec<FieldOrigin>,
}

#[derive(Clone, Copy)]
pub(super) enum Mode<'scope, 'context, 'source> {
    Selected(Selection<'scope, 'context, 'source>),
    Observed,
}

#[derive(Clone, Copy)]
pub(super) struct Selection<'scope, 'context, 'source> {
    pub(super) requirements: &'scope PaintRequirements,
    pub(super) index: &'scope PaintTagIndex<'scope>,
    pub(super) paint: &'scope FieldOrigin,
    pub(super) tags: &'scope CapturedTags<'context, 'source>,
}

pub(super) fn read<'source>(
    archive: &'source Archive,
    input: &'source OriginalCatalogInput<'source, 'source>,
    cancel: Option<&CancelToken>,
    mode: Mode<'_, '_, 'source>,
) -> Result<Fleet, CatalogError> {
    let forge = input.forge();
    let files = ArchiveFiles::new(archive);

    let mut fleet = Fleet {
        links: Vec::new(),
        vehicles: Vec::new(),
        records: CatalogRecordCoverage::default(),
        dependencies: EquipmentDependencyCoverage::default(),
        origins: Vec::new(),
    };
    let context = ShipContext {
        input,
        files: &files,
        cancel,
        mode,
    };
    let mut trees = TreeBuilder::new();
    let mut ledger = ExportLedger::default();
    for record in forge.records() {
        checkpoint(cancel)?;
        if record
            .record_path()
            .is_ok_and(|path| !Kind::Ships.matches_record_path(path))
        {
            continue;
        }
        let (selected, header) = owners::admitted(input, &record, Kind::Ships, &mut fleet.records)?;
        fleet.origins.push(header);
        if !selected {
            fleet.observe_rejected_control(&context, &record)?;
            continue;
        }
        let capture = Arc::new(Capture::for_input(
            input,
            &ExportLedger::default(),
            cancel,
            Kind::Loadouts,
        ));
        trees.set_read_observer(Some(capture.clone()));
        let tree = trees.build(&record);
        trees.set_read_observer(None);
        let tree = match tree {
            Ok(tree) => tree,
            Err(DataForgeError::ObservationStopped) => {
                capture.finish()?;
                return Err(CatalogError::Cancelled);
            }
            Err(_) => {
                ledger.merge(capture.finish()?);
                fleet.records.unreadable_bodies.push(record.index());
                continue;
            }
        };
        fleet.project(&context, &record, &tree, &capture, &mut ledger)?;
    }
    fleet.dependencies.finish(archive, &ledger)?;
    Ok(fleet)
}

struct ShipContext<'context, 'tags, 'source> {
    input: &'source OriginalCatalogInput<'source, 'source>,
    files: &'context ArchiveFiles<'source>,

    cancel: Option<&'context CancelToken>,
    mode: Mode<'context, 'tags, 'source>,
}

impl Fleet {
    fn observe_rejected_control(
        &mut self,
        context: &ShipContext<'_, '_, '_>,
        record: &Record<'_>,
    ) -> Result<(), CatalogError> {
        let (Ok(path), Ok(name), Ok(source_type)) =
            (record.record_path(), record.name(), record.type_name())
        else {
            return Ok(());
        };
        if Exosuit::from_header(path, name, source_type).is_none() {
            return Ok(());
        }
        let tree = record.tree().map_err(CatalogError::DataForge)?;
        let scope = context.input.record_scope(record, &tree)?;
        let fields = OriginalFlowFields::read(&scope, context.cancel)?;
        let rejected = selection::observe_exosuit_rejection(&fields)?;
        if !rejected.source_set_complete() {
            self.records.incomplete_fields.push(record.index());
        }
        self.origins.push(rejected);
        Ok(())
    }

    fn project<'source>(
        &mut self,
        context: &ShipContext<'_, '_, 'source>,
        record: &Record<'source>,
        tree: &RecordTree<'source>,
        capture: &Arc<Capture<'source>>,
        ledger: &mut ExportLedger,
    ) -> Result<(), CatalogError> {
        let scope = context.input.record_scope(record, tree)?;
        let fields = OriginalFlowFields::read(&scope, context.cancel)?;
        let body = record_inputs::observe(tree, &fields)?;
        let control = selection::observe_exosuit_control(context.input, record, &fields)?;
        let control_complete = control
            .as_ref()
            .is_none_or(|value| value.origin().source_set_complete());
        self.origins
            .extend(control.iter().map(|value| value.origin().clone()));
        let origins = context.input.origins();
        let header = origins.record(record.index());
        let guid = header.observe_header(
            RecordHeaderField::Guid,
            p4kx_extraction::SourceUseRole::Payload,
        )?;
        let guid = origins.uses.origin(&[guid], true);
        self.origins.push(
            origins
                .uses
                .origin_with_origins([&body.origin, &guid], true)?,
        );
        if !body.origin.source_set_complete() || !control_complete {
            self.records.incomplete_fields.push(record.index());
        }
        let positive = self.project_ports(context, capture, &fields, guid, body.has_vehicle)?;
        ledger.merge(capture.finish()?);
        if positive {
            let index = header.observe_header(
                RecordHeaderField::RecordIndex,
                p4kx_extraction::SourceUseRole::Payload,
            )?;
            self.origins.push(origins.uses.origin(&[index], true));
        }
        Ok(())
    }
}

impl<'source> ShipContext<'_, '_, 'source> {
    fn vehicle<'tree>(
        &self,
        record: &Record<'source>,
        tree: &RecordTree<'source>,
        capture: &Arc<Capture<'source>>,
        coverage: &mut EquipmentDependencyCoverage,
        mode: PaintSurveyMode<'_, 'tree>,
    ) -> Result<PaintVehicleRead<'tree>, CatalogError> {
        let read = p4kx_assembly::read_observed_vehicle_tree(
            self.input.forge(),
            record,
            tree,
            self.files,
            capture.clone(),
        );
        let result = match read {
            Ok(Some(implementation)) => {
                let result = capture.paint_vehicle_survey(
                    record.index(),
                    &implementation,
                    self.files.archive(),
                    mode,
                )?;
                if result.ports.unreadable.is_some()
                    || result
                        .origin
                        .as_ref()
                        .is_none_or(|origin| !origin.source_set_complete())
                {
                    coverage.source_incomplete(record.index());
                }
                result
            }
            Ok(None) => {
                coverage.source_incomplete(record.index());
                PaintVehicleRead::default()
            }
            Err(LoadoutError::MissingVehicleImplementation { path }) => {
                checkpoint(self.cancel)?;
                let proof = capture.paint_missing_vehicle_survey(
                    record.index(),
                    &path,
                    self.files.archive(),
                )?;
                if !proof.source_set_complete() {
                    coverage.source_incomplete(record.index());
                }
                PaintVehicleRead {
                    origin: Some(proof),
                    ..PaintVehicleRead::default()
                }
            }
            Err(LoadoutError::ObservationStopped) => {
                capture.finish()?;
                return Err(CatalogError::Cancelled);
            }
            Err(_) => {
                checkpoint(self.cancel)?;
                coverage.record_failure(record.index());
                PaintVehicleRead::default()
            }
        };
        Ok(result)
    }
}
