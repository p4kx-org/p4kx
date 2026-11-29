// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::EntityNode;
use p4kx_extraction::Archive;

use super::{Capture, Contributions, VehicleFiles};
use crate::catalog_read::original::EntryCapture;
use crate::loadout::ledger::{MissingVehicleSource, typed};
use crate::{CatalogError, ExportAccountingError};

impl Capture<'_> {
    pub(crate) fn missing_vehicle_port_source(
        &self,
        node: &EntityNode,
        archive: &Archive,
    ) -> Result<Option<MissingVehicleSource>, CatalogError> {
        let Some((path, record_index)) =
            typed::only_root_vehicle_path(node).zip(node.record_index())
        else {
            return Ok(None);
        };
        let input = self
            .input
            .ok_or(ExportAccountingError::UnboundHealthSubject)?;
        let state = self.lock()?;
        let missing;
        let call = if node.vehicle().is_some() {
            state.port_vehicles.call(record_index)
        } else {
            missing = state.missing_port_vehicle(input, record_index, path)?;
            missing.as_ref()
        };
        let Some(call) = call else {
            return Ok(None);
        };
        let files = VehicleFiles {
            entries: Some(EntryCapture::for_input(input)),
            state: &state,
            call: Some(call),
        };
        let mut proof = Contributions::default();
        let directory_complete = files.observe_file_choices(Some(archive), &mut proof)?;
        if !directory_complete || !proof.into_parts().1 {
            return Ok(None);
        }
        let missing_source = match node.vehicle() {
            Some(vehicle)
                if call.modification_observed
                    && vehicle.missing_explicit_patch_is_only_port_inventory_gap() =>
            {
                files
                    .missing_explicit_patch_path(vehicle, directory_complete)
                    .map(MissingVehicleSource::patch)
            }
            Some(_) => None,
            None => MissingVehicleSource::implementation(&call.files),
        };
        drop(state);
        Ok(missing_source)
    }
}
