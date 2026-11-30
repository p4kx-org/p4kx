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
use crate::export_ledger::ExportLedger;
use crate::guid_text::CatalogGuid;
use crate::loadout::ledger::Capture;
use crate::paint::{PaintOwner, PaintRequirements, ShipPaintMatches};
use crate::paint_port::VehiclePorts;
use crate::record_header_field::RecordHeaderField;
use crate::selection::{self, Exosuit};
use crate::{CatalogError, Kind, ship};

pub(super) struct Fleet {
    pub(super) matches: ShipPaintMatches,
    pub(super) records: CatalogRecordCoverage,
    pub(super) dependencies: EquipmentDependencyCoverage,
    pub(super) origins: Vec<FieldOrigin>,
}

#[derive(Clone, Copy)]
pub(super) struct Selection<'scope> {
    pub(super) requirements: &'scope PaintRequirements,
    pub(super) index: &'scope PaintTagIndex<'scope>,
}

pub(super) fn read<'source>(
    archive: &'source Archive,
    input: &'source OriginalCatalogInput<'source, 'source>,
    cancel: Option<&CancelToken>,
    selection: Option<Selection<'_>>,
) -> Result<Fleet, CatalogError> {
    let forge = input.forge();
    let files = ArchiveFiles::new(archive);

    let mut fleet = Fleet {
        matches: ShipPaintMatches::default(),
        records: CatalogRecordCoverage::default(),
        dependencies: EquipmentDependencyCoverage::default(),
        origins: Vec::new(),
    };
    let context = ShipContext {
        input,
        files: &files,
        cancel,
        selection,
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

struct ShipContext<'context, 'source> {
    input: &'source OriginalCatalogInput<'source, 'source>,
    files: &'context ArchiveFiles<'source>,

    cancel: Option<&'context CancelToken>,
    selection: Option<Selection<'context>>,
}

impl Fleet {
    fn observe_rejected_control(
        &mut self,
        context: &ShipContext<'_, '_>,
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
        context: &ShipContext<'_, 'source>,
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
        self.origins.push(
            origins
                .uses
                .origin_with_origins([&body.origin, &origins.uses.origin(&[guid], true)], true)?,
        );
        if !body.origin.source_set_complete() || !control_complete {
            self.records.incomplete_fields.push(record.index());
        }
        let mut ports = ship::paint_ports(tree);
        if body.has_vehicle {
            let (effective, proof) =
                context.vehicle(record, tree, capture, &mut self.dependencies)?;
            ports.extend(effective.ports);
            self.origins.extend(proof);
        }
        ledger.merge(capture.finish()?);
        if !ports.is_empty() {
            let tags = ship::lowered_tags(tree);
            if context.selection.is_none_or(|selection| {
                selection
                    .requirements
                    .accepts(&ports, &tags, selection.index)
            }) {
                let index = header.observe_header(
                    RecordHeaderField::RecordIndex,
                    p4kx_extraction::SourceUseRole::Payload,
                )?;
                self.origins.push(origins.uses.origin(&[index], true));
                self.matches.add(
                    PaintOwner {
                        record_index: record.index(),
                        guid: CatalogGuid(record.guid()),
                    },
                    ports,
                    || tags,
                );
            }
        }
        Ok(())
    }
}

impl<'source> ShipContext<'_, 'source> {
    fn vehicle(
        &self,
        record: &Record<'source>,
        tree: &RecordTree<'source>,
        capture: &Arc<Capture<'source>>,
        coverage: &mut EquipmentDependencyCoverage,
    ) -> Result<(VehiclePorts, Option<FieldOrigin>), CatalogError> {
        let read = p4kx_assembly::read_observed_vehicle_tree(
            self.input.forge(),
            record,
            tree,
            self.files,
            capture.clone(),
        );
        let result = match read {
            Ok(Some(implementation)) => {
                let ports = VehiclePorts::of(Some(&implementation), None, &[]);
                let proof = capture.paint_vehicle_survey(
                    record.index(),
                    &implementation,
                    self.files.archive(),
                )?;
                if ports.unreadable.is_some() || !proof.source_set_complete() {
                    coverage.source_incomplete(record.index());
                }
                (ports, Some(proof))
            }
            Ok(None) => {
                coverage.source_incomplete(record.index());
                (VehiclePorts::default(), None)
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
                (VehiclePorts::default(), Some(proof))
            }
            Err(LoadoutError::ObservationStopped) => {
                capture.finish()?;
                return Err(CatalogError::Cancelled);
            }
            Err(_) => {
                checkpoint(self.cancel)?;
                coverage.record_failure(record.index());
                (VehiclePorts::default(), None)
            }
        };
        Ok(result)
    }
}
