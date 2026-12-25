// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{FieldOrigin, SharedFieldOrigin, SourceEvidenceError, SourceUse, SourceUses};

use super::standalone_vehicle_path::VehiclePath;
use super::vehicle_measurement_capture::MeasurementCapture;
use crate::catalog_read::original::{
    AuthoredEntryPath, OriginalDatum, RecordSubject, VehicleCaller, VehicleFileSelection,
};
use crate::catalog_v3::authored_fields::ship_source_read::ShipAggregateOperands;
use crate::ship_base::{ThresholdOrigins, VehicleKindPath};

/// Per-resolution staging, independent of cache-lifetime file proofs.
#[derive(Default)]
pub(super) struct VehicleCapture {
    pub(super) pending: Option<PendingVehicle>,
}

pub(super) struct PendingVehicle {
    pub(super) subject: RecordSubject,
    pub(super) operands: ShipAggregateOperands,
    pub(super) kind_path: VehicleKindPath,
    pub(super) kind_path_origin: FieldOrigin,
    pub(super) files: Vec<VehicleFileSelection>,
    pub(super) cargo_port_selectors: Vec<AuthoredEntryPath>,
    pub(super) cargo_empty_targets: Vec<FieldOrigin>,
    pub(super) cargo_choices_incomplete: bool,
    pub(super) selected: Option<SelectedVehicle>,
    pub(super) mass: MetricContributions,
    pub(super) hull: MetricContributions,
    pub(super) thresholds: Option<Box<ThresholdOrigins>>,
    pub(super) measurements: Option<Box<MeasurementCapture>>,
    pub(super) totals_seen: bool,
}

pub(super) struct SelectedVehicle {
    pub(super) tags: super::vehicle_tags::CapturedTags,
    pub(super) caller: VehicleCaller,
    pub(super) membership: Contributions,
    pub(super) rolling: FieldOrigin,
    pub(super) gear_fields: Option<super::running_gear::CapturedGear>,
    pub(super) unavailable_inputs: bool,
    pub(super) base_path: Option<Box<VehiclePath>>,
    pub(super) threshold_documents: Option<SharedFieldOrigin>,
    pub(super) patch_path_origin: Option<Box<FieldOrigin>>,
    pub(super) missing_patch: Option<p4kx_assembly::LoadoutFileObservation>,
}

#[derive(Default)]
pub(super) struct MetricContributions {
    pub(super) value: Contributions,
    pub(super) choice: Contributions,
    pub(super) invalid_number: bool,
}

#[derive(Clone)]
pub(super) struct Contributions {
    uses: Vec<SourceUse>,
    complete: bool,
}

impl Default for Contributions {
    fn default() -> Self {
        Self {
            uses: Vec::new(),
            complete: true,
        }
    }
}

impl Contributions {
    pub(super) const fn new(uses: Vec<SourceUse>, complete: bool) -> Self {
        Self { uses, complete }
    }

    pub(super) fn shared(&self, sources: &SourceUses) -> SharedFieldOrigin {
        sources.shared_origin(&self.uses, self.complete)
    }

    pub(super) fn origin_with_shared(
        &self,
        sources: &SourceUses,
        basis: &SharedFieldOrigin,
    ) -> Result<FieldOrigin, SourceEvidenceError> {
        sources.origin_with_shared(basis, &self.uses, self.complete)
    }

    /// Discards the branch's added operands and completeness changes after projection.
    pub(super) fn branch<T>(&mut self, project: impl FnOnce(&mut Self) -> T) -> T {
        let count = self.uses.len();
        let complete = self.complete;
        let result = project(self);
        self.uses.truncate(count);
        self.complete = complete;
        result
    }

    pub(super) fn into_parts(self) -> (Vec<SourceUse>, bool) {
        (self.uses, self.complete)
    }

    pub(super) fn add(&mut self, datum: OriginalDatum<()>) {
        let (_, uses, complete) = datum.into_parts();
        self.uses.extend(uses);
        self.complete &= complete;
    }

    pub(super) fn extend(&mut self, other: Self) {
        self.uses.extend(other.uses);
        self.complete &= other.complete;
    }

    pub(super) fn extend_from(&mut self, other: &Self) {
        self.uses.extend_from_slice(&other.uses);
        self.complete &= other.complete;
    }

    pub(super) const fn incomplete(&mut self) {
        self.complete = false;
    }

    pub(super) fn origin(&self, sources: &SourceUses) -> FieldOrigin {
        sources.origin(&self.uses, self.complete)
    }
}
