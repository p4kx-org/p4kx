// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{
    LoadoutDocumentKind, LoadoutError, LoadoutFileError, LoadoutFileObservation,
    VehicleImplementation,
};
use p4kx_extraction::{SourceValueState, SourcedValue};
use schemars::JsonSchema;
use serde::Serialize;

use super::vehicle_capture;
use super::vehicle_stage::PendingVehicle;
use crate::catalog_read::original::VehicleFileSelection;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
enum VehicleSourceKind {
    VehicleImplementation,
    VehiclePatch,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct MissingVehicleSource {
    kind: VehicleSourceKind,
    #[schemars(length(min = 1))]
    paths: Vec<String>,
}

#[derive(Clone, Copy)]
pub(crate) enum ShipVehicleField {
    Tags,
    Kind,
    Metric,
}

impl MissingVehicleSource {
    pub(super) fn implementation(files: &[VehicleFileSelection]) -> Option<Self> {
        if files.is_empty() {
            return None;
        }
        let paths = files
            .iter()
            .map(|file| {
                file.missing_archive_path(LoadoutDocumentKind::VehicleImplementation)
                    .map(str::to_owned)
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            kind: VehicleSourceKind::VehicleImplementation,
            paths,
        })
    }

    pub(super) fn patch(path: &str) -> Self {
        Self {
            kind: VehicleSourceKind::VehiclePatch,
            paths: vec![path.to_owned()],
        }
    }

    pub(crate) fn affects<T>(&self, field: ShipVehicleField, cell: &SourcedValue<T>) -> bool {
        if cell.origin().source_set_complete() {
            return false;
        }
        match field {
            ShipVehicleField::Tags => true,
            ShipVehicleField::Kind => {
                matches!(
                    cell.state(),
                    SourceValueState::Present | SourceValueState::Absent
                )
            }
            ShipVehicleField::Metric => {
                self.kind == VehicleSourceKind::VehicleImplementation
                    && matches!(
                        cell.state(),
                        SourceValueState::Present | SourceValueState::Unreadable
                    )
            }
        }
    }
}

pub(super) fn explicit_patch(vehicle: &VehicleImplementation) -> Option<&LoadoutFileObservation> {
    let [LoadoutError::MissingVehicleImplementation { path }] = vehicle.issues() else {
        return None;
    };
    let [attempt] = path.attempts() else {
        return None;
    };
    (attempt.kind() == LoadoutDocumentKind::VehiclePatch
        && attempt.source().is_missing_archive()
        && matches!(attempt.read_outcome(), Err(LoadoutFileError::NotFound)))
    .then_some(attempt)
}

pub(super) fn only_missing_patch(
    vehicle: &VehicleImplementation,
) -> Option<&LoadoutFileObservation> {
    explicit_patch(vehicle).filter(|_| {
        vehicle
            .structure_evidence()
            .is_some_and(|source| source.missing_explicit_patch_is_only_rolling_gap())
    })
}

pub(super) fn read(pending: &PendingVehicle, physics_used: bool) -> Option<MissingVehicleSource> {
    if pending.operands.vehicle.value() != Some(&true) {
        return None;
    }
    match &pending.selected {
        None if !physics_used || vehicle_capture::known(&pending.operands.physics) => {
            MissingVehicleSource::implementation(&pending.files)
        }
        Some(selected) => {
            let missing = selected.missing_patch.as_ref()?;
            let path = pending
                .files
                .iter()
                .find(|file| file.matches(missing, &selected.caller))?
                .missing_archive_path(LoadoutDocumentKind::VehiclePatch)?;
            Some(MissingVehicleSource::patch(path))
        }
        _ => None,
    }
}
