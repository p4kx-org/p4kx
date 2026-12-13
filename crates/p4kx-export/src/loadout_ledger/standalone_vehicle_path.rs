// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{LoadoutDocumentKind, VehicleImplementation};
use p4kx_extraction::{Archive, FieldOrigin, SourceUseRole};

use super::vehicle_capture;
use super::vehicle_stage::{Contributions, PendingVehicle};
use crate::catalog_read::original::{
    AuthoredEntryPath, EntryCapture, FileGraph, VehicleCaller, VehicleFileSelection,
};
use crate::{CatalogError, ExportAccountingError};

/// The successful base request and the consulted prefix of its fallback sequence.
pub(super) struct VehiclePath {
    origin: FieldOrigin,
    needs_directory: bool,
}

impl VehiclePath {
    pub(super) fn finish(
        self,
        capture: &EntryCapture<'_>,
        archive: &Archive,
    ) -> Result<FieldOrigin, CatalogError> {
        if !self.needs_directory {
            return Ok(self.origin);
        }
        capture.check_archive(archive.input_origin())?;
        let uses = capture.source_uses();
        let directory = uses.observe_root_directory_paths(archive)?;
        let complete =
            directory.is_some() && crate::export_archive_health::inventory(archive).is_none();
        let absence = uses.origin(directory.as_slice(), complete);
        Ok(uses.origin_with_origins([&self.origin, &absence], true)?)
    }
}

pub(super) fn capture(
    graph: &FileGraph,
    pending: &PendingVehicle,
    caller: &VehicleCaller,
    capture: &EntryCapture<'_>,
    implementation: &VehicleImplementation,
) -> Result<Option<Box<VehiclePath>>, CatalogError> {
    let kind = LoadoutDocumentKind::VehicleImplementation;
    let Some(structure) = implementation.structure_evidence() else {
        return Ok(None);
    };
    let Some(winner) = structure
        .applied_documents()
        .find(|file| file.kind() == kind)
    else {
        return Ok(None);
    };
    let mut proof = Contributions::default();
    let mut needs_directory = false;
    for file in pending
        .files
        .iter()
        .filter(|file| file.operation().kind() == kind)
    {
        if !file.caller().is_same_call(caller) {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let operation = file.operation();
        let candidate = graph.selection(operation)?.candidate()?;
        if file.matches(winner, caller) {
            if candidate.as_str() != implementation.path() {
                return Err(ExportAccountingError::ConflictingSourceDatum.into());
            }
            let origin = winning_path_origin(file, pending, caller, capture, &candidate, proof)?;
            return Ok(Some(Box::new(VehiclePath {
                origin,
                needs_directory,
            })));
        }
        if file.missing_archive_path(kind).is_none() {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let archive = operation
            .source()
            .archive_input_origin()
            .ok_or(ExportAccountingError::UnboundHealthSubject)?;
        capture.check_archive(archive)?;
        let (inputs, complete) = candidate.selector_inputs()?;
        proof.extend(Contributions::new(inputs, complete));
        needs_directory = true;
    }
    Err(ExportAccountingError::UnobservedFailure.into())
}

fn winning_path_origin(
    file: &VehicleFileSelection,
    pending: &PendingVehicle,
    caller: &VehicleCaller,
    capture: &EntryCapture<'_>,
    candidate: &AuthoredEntryPath,
    mut proof: Contributions,
) -> Result<FieldOrigin, CatalogError> {
    let request = candidate.retain_in(capture)?;
    let (_, inputs, complete) = request.into_parts();
    proof.extend(Contributions::new(inputs, complete));
    let reused = candidate.record_owner()? != caller.record_index()?;
    if reused {
        proof.add(caller.selection()?);
    }
    proof.add(file.attempt(capture, None, false)?);
    proof.add(
        file.projected_payload(capture, SourceUseRole::Selector)?
            .ok_or(ExportAccountingError::UnobservedFailure)?,
    );
    let sources = capture.source_uses();
    let request = proof.origin(sources);
    let operands = &pending.operands;
    let selectors = [&request, operands.vehicle.origin()]
        .into_iter()
        .chain(reused.then_some(operands.modification.origin()));
    // The replay observer does not retain every operand of the original cache key.
    let complete = !reused && vehicle_capture::known(&operands.vehicle);
    Ok(sources.origin_with_origins(selectors, complete)?)
}
