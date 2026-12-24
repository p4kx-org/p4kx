// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

#[path = "loadout_ledger/alignment.rs"]
mod alignment;
#[path = "loadout_ledger/attachment_values.rs"]
mod attachment_values;
#[path = "loadout_ledger/body_failure_origin.rs"]
mod body_failure_origin;
#[path = "loadout_ledger/cargo_record_effect.rs"]
mod cargo_record_effect;
#[path = "loadout_ledger/cargo_storage.rs"]
mod cargo_storage;
#[path = "loadout_ledger/cargo_type.rs"]
mod cargo_type;
#[path = "loadout_ledger/cargo_xml_effect.rs"]
mod cargo_xml_effect;
#[path = "loadout_ledger/complete_inspections.rs"]
mod complete_inspections;
#[path = "loadout_ledger/docking.rs"]
mod docking;
#[path = "loadout_ledger/file_dependencies.rs"]
mod file_dependencies;
#[path = "loadout_ledger/file_proofs.rs"]
mod file_proofs;
#[path = "loadout_ledger/files.rs"]
mod files;
#[path = "loadout_ledger/vehicle_value_reads.rs"]
mod vehicle_value_reads;
pub(crate) use vehicle_value_reads::VehicleValueReads;
#[cfg(test)]
#[path = "loadout_ledger/name_tests.rs"]
mod name_tests;
pub(crate) use complete_inspections::CompleteInspections;

#[path = "loadout_ledger/observer.rs"]
mod observer;
#[path = "loadout_ledger/operation.rs"]
mod operation;
#[path = "loadout_ledger/outcome_origin.rs"]
mod outcome_origin;
#[path = "loadout_ledger/path_capture.rs"]
mod path_capture;
#[path = "loadout_ledger/path_observer.rs"]
mod path_observer;
#[path = "loadout_ledger/path_proofs.rs"]
mod path_proofs;
#[path = "loadout_ledger/port_attributes.rs"]
mod port_attributes;
pub(crate) use port_attributes::{flag_words, port_field, tag_words, text as port_text};
#[path = "loadout_ledger/port_type_attributes.rs"]
mod port_type_attributes;
#[path = "loadout_ledger/root_index.rs"]
pub(super) mod root_index;
#[path = "loadout_ledger/running_gear.rs"]
mod running_gear;
#[path = "loadout_ledger/standalone_placement.rs"]
mod standalone_placement;
#[path = "loadout_ledger/standalone_vehicle_path.rs"]
mod standalone_vehicle_path;
#[path = "loadout_ledger/supplier_origins.rs"]
mod supplier_origins;
#[path = "loadout_ledger/typed.rs"]
mod typed;
#[path = "loadout_ledger/vehicle_capture.rs"]
mod vehicle_capture;
#[path = "loadout_ledger/vehicle_fields.rs"]
mod vehicle_fields;
#[path = "loadout_ledger/vehicle_measurement_capture.rs"]
mod vehicle_measurement_capture;
#[path = "loadout_ledger/vehicle_result.rs"]
mod vehicle_result;
#[path = "loadout_ledger/vehicle_source_absence.rs"]
mod vehicle_source_absence;
#[path = "loadout_ledger/vehicle_stage.rs"]
mod vehicle_stage;
#[path = "loadout_ledger/vehicle_tags.rs"]
mod vehicle_tags;

pub(super) use attachment_values::AttachmentValues;
pub(crate) use port_vehicle_sources::{
    PaintSurveyMode, PaintVehicleRead, VehiclePortRead, structure_binding,
};
pub(crate) use standalone_placement::LoadoutPlacementOrigins;
pub(crate) use vehicle_result::{ShipAggregateValues, ShipVehicleValues};
pub(crate) use vehicle_source_absence::{MissingVehicleSource, ShipVehicleField};
pub(crate) use vehicle_tags::VehicleTags;

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashSet};
use std::ops::ControlFlow;
use std::sync::{Mutex, MutexGuard};

use p4kx_extraction::{CancelToken, SourceUses};

use self::file_proofs::FileProofs;
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_read::original::FileGraph;
use crate::export_field_inspection::FieldInspection;
use crate::export_ledger::{ExportAccountingError, ExportLedger};
use crate::record_observation::RecordObservation;

struct State {
    ledger: ExportLedger,
    inspections: BTreeMap<u32, FieldInspection>,
    files: FileProofs,
    cargo_type_origins: BTreeMap<u32, cargo_type::CargoTypeProof>,
    cargo_storage_origins: BTreeMap<u32, cargo_storage::CargoStorageProof>,
    paths: path_proofs::PathProofs,
    port_attributes: port_attributes::RecordPortAttributes,
    references: reference_proofs::ReferenceProofs,
    non_entity_references: Option<Box<outcome_origin::NonEntityReferences>>,
    body_failures: Option<Box<body_failure_origin::BodyFailureOrigins>>,
    classes: class_proofs::ClassProofs,
    graph: FileGraph,
    vehicles: vehicle_stage::VehicleCapture,
    port_vehicles: port_vehicle_calls::PortVehicles,
    seen: HashSet<u32>,
    proofs: HashSet<u32>,
    failed_loadout_reads: HashSet<u32>,
    error: Option<CatalogError>,
}

impl State {
    fn new(source: &ExportLedger) -> Self {
        let mut state = Self {
            ledger: ExportLedger::default(),
            inspections: BTreeMap::new(),
            files: FileProofs::default(),
            cargo_type_origins: BTreeMap::new(),
            cargo_storage_origins: BTreeMap::new(),
            paths: path_proofs::PathProofs::default(),
            port_attributes: port_attributes::RecordPortAttributes::default(),
            references: reference_proofs::ReferenceProofs::default(),
            non_entity_references: None,
            body_failures: None,
            classes: class_proofs::ClassProofs::default(),
            graph: FileGraph::default(),
            vehicles: vehicle_stage::VehicleCapture::default(),
            port_vehicles: port_vehicle_calls::PortVehicles::default(),
            seen: HashSet::new(),
            proofs: HashSet::new(),
            failed_loadout_reads: HashSet::new(),
            error: None,
        };
        state.seed(source);
        state
    }

    fn merge_canonical(&mut self, mut ledger: ExportLedger) -> Result<(), ExportAccountingError> {
        for inspection in std::mem::take(&mut ledger.field_inspections) {
            match self.inspections.entry(inspection.record_index) {
                Entry::Vacant(slot) => {
                    slot.insert(inspection);
                }
                Entry::Occupied(mut slot) => slot.get_mut().merge(inspection)?,
            }
        }
        self.ledger.merge(ledger);
        Ok(())
    }

    fn seed(&mut self, source: &ExportLedger) {
        for proof in &source.field_inspections {
            self.seen.insert(proof.record_index);
            self.proofs.insert(proof.record_index);
        }
    }
}

/// The distinct rejected physical Record roles reached by a fleet resolver.
#[derive(Default)]
pub(crate) struct ResolverRejections(Mutex<HashSet<(u32, &'static str)>>);

/// Retains resolver proofs for cache lifetime and drains each caller's ledger delta.
pub(crate) struct Capture<'f> {
    input: Option<&'f OriginalCatalogInput<'f, 'f>>,
    name_sources: SourceUses,
    kind: crate::Kind,
    catalog_docking: bool,
    raw_mount_flags: MountFlagCapture,
    standalone_loadout: bool,
    vehicle_projection: VehicleProjection,
    vehicle_paint_ports: bool,
    state: Mutex<State>,
    complete_inspections: Option<&'f CompleteInspections<'f>>,
    rejections: Option<&'f ResolverRejections>,
    cancel: Option<CancelToken>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum VehicleProjection {
    Full,
    Cargo,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MountFlagCapture {
    Normalized,
    OriginalAndNormalized,
}

impl<'f> Capture<'f> {
    pub(crate) const fn with_rejections(
        mut self,
        rejections: Option<&'f ResolverRejections>,
    ) -> Self {
        self.rejections = rejections;
        self
    }

    fn first_rejection(
        &self,
        index: u32,
        code: &'static str,
    ) -> Result<bool, ExportAccountingError> {
        self.rejections.map_or(Ok(true), |rejections| {
            crate::export_evidence_lock::lock(&rejections.0)
                .map(|mut seen| seen.insert((index, code)))
        })
    }

    pub(crate) const fn with_mount_flags(mut self, capture: MountFlagCapture) -> Self {
        self.raw_mount_flags = capture;
        self
    }

    #[cfg(test)]
    pub(crate) fn new(source: &ExportLedger, cancel: Option<&CancelToken>) -> Self {
        Self::create(source, cancel, crate::Kind::Loadouts, SourceUses::default())
    }

    pub(crate) fn for_input(
        input: &'f OriginalCatalogInput<'f, 'f>,
        source: &ExportLedger,
        cancel: Option<&CancelToken>,
        kind: crate::Kind,
    ) -> Self {
        let mut capture = Self::create(source, cancel, kind, input.origins().uses.clone());
        capture.input = Some(input);
        capture
    }

    pub(crate) const fn with_standalone_loadout(mut self, enabled: bool) -> Self {
        self.standalone_loadout = enabled;
        self
    }

    pub(crate) const fn with_vehicle_projection(mut self, projection: VehicleProjection) -> Self {
        self.vehicle_projection = projection;
        self
    }

    pub(crate) const fn vehicle_projection(&self) -> VehicleProjection {
        self.vehicle_projection
    }

    pub(crate) const fn with_vehicle_paint_ports(mut self, enabled: bool) -> Self {
        self.vehicle_paint_ports = enabled;
        self
    }

    pub(crate) const fn with_catalog_docking(mut self, enabled: bool) -> Self {
        self.catalog_docking = enabled;
        self
    }

    pub(crate) const fn observes_standalone_loadout(&self) -> bool {
        self.standalone_loadout
    }

    pub(crate) fn check_input(
        &self,
        input: &OriginalCatalogInput<'_, '_>,
    ) -> Result<(), CatalogError> {
        if self
            .input
            .is_none_or(|original| !std::ptr::eq(original, input))
        {
            return Err(p4kx_extraction::SourceEvidenceError::ForeignEvidence.into());
        }
        Ok(())
    }

    fn admission<'read, 'source>(
        &self,
        record: &'read p4kx_extraction::Record<'source>,
    ) -> Result<RecordObservation<'read, 'source>, CatalogError> {
        self.input.map_or_else(
            || Ok(RecordObservation::accounting(record)),
            |input| RecordObservation::capture(input, record),
        )
    }

    fn check_record(&self, record: &p4kx_extraction::Record<'_>) -> Result<(), CatalogError> {
        if let Some(input) = self.input {
            input.record_context(record)?;
        }
        Ok(())
    }

    fn create(
        source: &ExportLedger,
        cancel: Option<&CancelToken>,
        kind: crate::Kind,
        name_sources: SourceUses,
    ) -> Self {
        Self {
            input: None,
            name_sources,
            kind,
            catalog_docking: false,
            raw_mount_flags: MountFlagCapture::Normalized,
            standalone_loadout: false,
            vehicle_projection: VehicleProjection::Full,
            vehicle_paint_ports: false,
            state: Mutex::new(State::new(source)),
            complete_inspections: None,
            rejections: None,
            cancel: cancel.cloned(),
        }
    }

    pub(crate) fn seed_proofs(&self, source: &ExportLedger) -> Result<(), CatalogError> {
        self.lock()?.seed(source);
        Ok(())
    }

    fn lock(&self) -> Result<MutexGuard<'_, State>, ExportAccountingError> {
        crate::export_evidence_lock::lock(&self.state)
    }

    pub(crate) fn record_error(&self, error: CatalogError) {
        if let Ok(mut state) = self.lock() {
            state.error.get_or_insert(error);
        }
    }

    fn fail(&self, error: CatalogError) -> ControlFlow<()> {
        self.record_error(error);
        ControlFlow::Break(())
    }

    pub(crate) fn cargo_context(
        &self,
    ) -> Result<(&'f OriginalCatalogInput<'f, 'f>, Option<&CancelToken>), CatalogError> {
        let input = self
            .input
            .ok_or(ExportAccountingError::UnboundHealthSubject)?;
        Ok((input, self.cancel.as_ref()))
    }

    fn stopped(&self) -> bool {
        self.cancel.as_ref().is_some_and(CancelToken::is_cancelled)
            || self.lock().map_or(true, |state| state.error.is_some())
    }

    pub(crate) fn missing_root(&self) {
        self.record_error(ExportAccountingError::MissingFieldInspection.into());
    }

    /// Propagates observer, poisoning or cancellation failures before publication.
    pub(crate) fn finish(&self) -> Result<ExportLedger, CatalogError> {
        let mut state = self.lock()?;
        if let Some(error) = state.error.take() {
            return Err(error);
        }
        if self.cancel.as_ref().is_some_and(CancelToken::is_cancelled) {
            return Err(CatalogError::Cancelled);
        }
        let mut ledger = std::mem::take(&mut state.ledger);
        let inspections = std::mem::take(&mut state.inspections);
        state.failed_loadout_reads.clear();
        drop(state);
        ledger.field_inspections.extend(inspections.into_values());
        Ok(ledger)
    }
}

#[cfg(test)]
#[path = "loadout_ledger/inspection_tests.rs"]
mod inspection_tests;
#[cfg(test)]
#[path = "loadout_ledger/tests.rs"]
mod tests;

#[path = "loadout_ledger/port_vehicle_calls.rs"]
mod port_vehicle_calls;
#[path = "loadout_ledger/port_vehicle_sources.rs"]
mod port_vehicle_sources;
#[path = "loadout_ledger/reference_capture.rs"]
mod reference_capture;
#[path = "loadout_ledger/reference_proofs.rs"]
mod reference_proofs;
#[path = "loadout_ledger/request_examples.rs"]
mod request_examples;

#[path = "loadout_ledger/class_capture.rs"]
mod class_capture;
#[path = "loadout_ledger/class_proofs.rs"]
mod class_proofs;
