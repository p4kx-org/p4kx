// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, FieldOrigin};

use super::super::vehicle_capture;
use super::super::vehicle_source_absence::{self, MissingVehicleSource};
use super::super::vehicle_stage::{Contributions, PendingVehicle};
use crate::catalog_read::original::{EntryCapture, VehicleFileSelection};
use crate::{CatalogError, ExportAccountingError};

pub(super) struct VehicleInputs {
    pub(super) origin: FieldOrigin,
    pub(super) missing_source: Option<Box<MissingVehicleSource>>,
}

pub(super) fn vehicle_inputs(
    pending: &PendingVehicle,
    capture: &EntryCapture<'_>,
    archive: &Archive,
    physics_used: bool,
) -> Result<VehicleInputs, CatalogError> {
    capture.check_archive(archive.input_origin())?;
    let uses = capture.source_uses();
    let needs_directory = pending
        .files
        .iter()
        .any(VehicleFileSelection::needs_directory);
    let directory = if needs_directory {
        uses.observe_root_directory_paths(archive)?
    } else {
        None
    };
    let directory_complete = crate::export_archive_health::inventory(archive).is_none();
    let mut attempts = Contributions::default();
    for file in &pending.files {
        attempts.add(file.attempt(capture, directory.as_ref(), directory_complete)?);
    }
    let attempts = attempts.origin(uses);
    let operands = &pending.operands;
    let mut origins = vec![operands.vehicle.origin(), &attempts];
    let mut complete = vehicle_capture::known(&operands.vehicle);
    let actual_caller = pending
        .selected
        .as_ref()
        .map(|selected| &selected.caller)
        .or_else(|| pending.files.first().map(VehicleFileSelection::caller));
    let caller;
    if let Some(actual) = actual_caller {
        if pending
            .files
            .iter()
            .any(|file| !file.caller().is_same_call(actual))
        {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let mut selected_caller = Contributions::default();
        selected_caller.add(actual.selection()?);
        caller = selected_caller.origin(uses);
        origins.extend([&caller, operands.modification.origin()]);
        complete &= vehicle_capture::known(&operands.modification);
    }
    let missing_source = if directory.is_some()
        && directory_complete
        && complete
        && origins.iter().all(|origin| origin.source_set_complete())
    {
        vehicle_source_absence::read(pending, physics_used).map(Box::new)
    } else {
        None
    };
    if pending.selected.is_none() && !known_empty_vehicle(pending) {
        complete = false;
    }
    Ok(VehicleInputs {
        origin: uses.origin_with_origins(origins, complete)?,
        missing_source,
    })
}

fn known_empty_vehicle(pending: &PendingVehicle) -> bool {
    let vehicle = &pending.operands.vehicle;
    vehicle_capture::known(vehicle) && vehicle.value() != Some(&true)
}

impl PendingVehicle {
    pub(in super::super) fn unavailable_inputs(&self) -> bool {
        self.selected.as_ref().map_or_else(
            || !known_empty_vehicle(self),
            |selected| selected.unavailable_inputs,
        )
    }
}
