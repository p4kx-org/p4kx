// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_assembly::{
    ArchiveFiles, LoadoutError, LoadoutFileError, LoadoutFiles, VehicleImplementation,
    VehicleStructureEvidence, read_observed_vehicle_tree,
};
use p4kx_extraction::{
    Archive, CancelToken, DataForge, Record, RecordTree, SourceUseRole, SourceValueState,
};

use super::super::vehicle_capture;
use super::{Capture, Contributions, VehicleFiles};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_read::original::EntryCapture;
use crate::digest::Digest;
use crate::variant_evidence::VariantEvidence;
use crate::{CatalogError, ExportAccountingError};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    Digest(Digest),
    NoConfiguredVehicle,
    MissingImplementation,
    MissingExplicitPatch,
    Unavailable,
}

pub(crate) struct VehicleStructure {
    pub(crate) decision: Decision,
    pub(crate) evidence: VariantEvidence,
}

#[derive(Clone, Copy)]
pub(crate) struct Operands<'input> {
    pub(crate) record_index: u32,
    pub(crate) vehicle: &'input p4kx_extraction::SourcedValue<bool>,
    pub(crate) modification: &'input p4kx_extraction::SourcedValue<bool>,
}

/// Binds one original observed Vehicle read and its reported comparison outcome.
pub(crate) fn read<'source>(
    capture: &Arc<Capture<'source>>,
    files: &ArchiveFiles<'source>,
    record: &Record<'source>,
    tree: &RecordTree<'source>,
    operands: Operands<'_>,
) -> Result<VehicleStructure, CatalogError> {
    if operands.record_index != record.index()
        || capture.kind != crate::Kind::Loadouts
        || !files.verifies_entries()
    {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    }
    let input = capture
        .input
        .ok_or(ExportAccountingError::UnboundHealthSubject)?;
    capture.check_record(record)?;
    capture.begin_loadout_vehicles()?;
    let outcome = read_observed_vehicle_tree(input.forge(), record, tree, files, capture.clone());
    capture.finish()?;
    bind(
        capture,
        input,
        files.archive(),
        record.index(),
        operands,
        outcome,
    )
}

fn bind(
    capture: &Capture<'_>,
    input: &OriginalCatalogInput<'_, '_>,
    archive: &Archive,
    record_index: u32,
    operands: Operands<'_>,
    outcome: Result<Option<Arc<VehicleImplementation>>, LoadoutError>,
) -> Result<VehicleStructure, CatalogError> {
    let state = capture.lock()?;
    let sourced_definition = vehicle_capture::known(operands.vehicle);
    let configured = operands.vehicle.value() == Some(&true);
    let sourced_modification = vehicle_capture::known(operands.modification);
    let entries = EntryCapture::for_input(input);
    entries.check_archive(archive.input_origin())?;
    let mut proof = Contributions::default();
    let decision = match outcome {
        Ok(None) if sourced_definition && !configured => Decision::NoConfiguredVehicle,
        Ok(None) => Decision::Unavailable,
        Ok(Some(vehicle)) => {
            let files = VehicleFiles {
                state: &state,
                entries: Some(entries),
                call: state.port_vehicles.call(record_index).map(Into::into),
            };
            let directory_complete = files.observe_file_choices(Some(archive), &mut proof)?;
            let operands_complete = sourced_definition && configured && sourced_modification;
            let decision = structure(&vehicle, operands_complete, || {
                files
                    .missing_explicit_patch_path(&vehicle, directory_complete)
                    .is_some()
            });
            files.bind_structure(&vehicle, &decision, &mut proof)?;
            decision
        }
        Err(error) => {
            let (call, missing) = match error {
                LoadoutError::MissingVehicleImplementation { path } => (
                    state.missing_port_vehicle(input, record_index, &path)?,
                    true,
                ),
                LoadoutError::ObservationStopped => return Err(CatalogError::Cancelled),
                _ => (state.failed_port_vehicle(input, record_index)?, false),
            };
            let files = VehicleFiles {
                state: &state,
                entries: Some(entries),
                call: call.as_ref().map(Into::into),
            };
            files.observe_file_choices(Some(archive), &mut proof)?;
            if missing && call.is_some() && configured && sourced_definition {
                Decision::MissingImplementation
            } else {
                Decision::Unavailable
            }
        }
    };
    drop(state);
    finish(&capture.name_sources, operands, decision, proof)
}

struct ComparisonFiles<'read> {
    files: &'read ArchiveFiles<'read>,
    cancel: Option<&'read CancelToken>,
}

impl LoadoutFiles for ComparisonFiles<'_> {
    fn read(&self, path: &str) -> Result<Vec<u8>, LoadoutFileError> {
        if self.cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(LoadoutFileError::ObservationStopped);
        }
        match self.files.read(path) {
            // A later hit cannot establish which file would win in the original directory.
            Err(LoadoutFileError::NotFound)
                if crate::export_archive_health::inventory(self.files.archive()).is_some() =>
            {
                Err(LoadoutFileError::UnprovedSelection)
            }
            outcome => outcome,
        }
    }
}

/// Compares the verified implementation without retaining declaration or file origins.
pub(crate) fn read_value<'source>(
    forge: &DataForge<'source>,
    files: &ArchiveFiles<'_>,
    record: &Record<'source>,
    tree: &RecordTree<'source>,
    operands: Operands<'_>,
    cancel: Option<&CancelToken>,
) -> Result<Decision, CatalogError> {
    if operands.record_index != record.index() || !files.verifies_entries() {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    }
    let configured = operands.vehicle.value() == Some(&true);
    let known = matches!(
        operands.modification.state(),
        SourceValueState::Present | SourceValueState::Null | SourceValueState::Absent
    );
    let files = ComparisonFiles { files, cancel };
    let read = VehicleImplementation::read_comparison_tree(forge, record, tree, &files, cancel);
    crate::catalog_query_session::checkpoint(cancel)?;
    Ok(match read {
        Ok(None) if !configured => Decision::NoConfiguredVehicle,
        Ok(Some(vehicle)) => structure(&vehicle, configured && known, || {
            // The only missing file reported on an otherwise loaded vehicle is its explicit patch.
            matches!(
                vehicle.issues(),
                [LoadoutError::MissingVehicleImplementation { .. }]
            )
        }),
        Err(LoadoutError::ObservationStopped) => return Err(CatalogError::Cancelled),
        Err(LoadoutError::MissingVehicleImplementation { .. }) if configured => {
            Decision::MissingImplementation
        }
        Ok(None) | Err(_) => Decision::Unavailable,
    })
}

fn structure(
    vehicle: &VehicleImplementation,
    complete: bool,
    missing_explicit_patch: impl FnOnce() -> bool,
) -> Decision {
    if !complete {
        return Decision::Unavailable;
    }
    if missing_explicit_patch() {
        return Decision::MissingExplicitPatch;
    }
    if let Ok(digest) = vehicle.complete_structure_digest() {
        return Decision::Digest(Digest::from_bytes(digest));
    }
    Decision::Unavailable
}

fn finish(
    sources: &p4kx_extraction::SourceUses,
    operands: Operands<'_>,
    decision: Decision,
    proof: Contributions,
) -> Result<VehicleStructure, CatalogError> {
    let (uses, complete) = proof.into_parts();
    let mut evidence = VariantEvidence::from_uses(
        sources,
        &uses,
        complete && decision != Decision::Unavailable,
    );
    let consulted_modification = matches!(
        decision,
        Decision::Digest(_) | Decision::MissingExplicitPatch | Decision::Unavailable
    )
    .then_some(operands.modification.origin());
    evidence.origin = sources.origin_with_origins(
        [&evidence.origin, operands.vehicle.origin()]
            .into_iter()
            .chain(consulted_modification),
        true,
    )?;
    let decision = if evidence.origin.source_set_complete() {
        decision
    } else {
        Decision::Unavailable
    };
    Ok(VehicleStructure { decision, evidence })
}

impl VehicleFiles<'_> {
    fn bind_structure(
        &self,
        vehicle: &VehicleImplementation,
        decision: &Decision,
        proof: &mut Contributions,
    ) -> Result<(), CatalogError> {
        let Some(evidence) = vehicle.structure_evidence() else {
            proof.incomplete();
            return Ok(());
        };
        let complete = match decision {
            Decision::MissingExplicitPatch => evidence.missing_explicit_patch_is_only_gap(),
            _ => evidence.is_complete(),
        };
        if !complete {
            proof.incomplete();
        }
        self.bind_structure_documents(&evidence, proof)?;
        for site in evidence.selectors() {
            self.retain(site, SourceUseRole::Selector, proof)?;
        }
        Ok(())
    }

    fn bind_structure_documents(
        &self,
        evidence: &VehicleStructureEvidence<'_>,
        proof: &mut Contributions,
    ) -> Result<(), CatalogError> {
        let (Some(entries), Some(call)) = (&self.entries, self.call) else {
            proof.incomplete();
            return Ok(());
        };
        let mut applied = 0;
        for selected in call.files {
            let committed = evidence
                .applied_documents()
                .any(|file| selected.matches(file, call.caller));
            let role = if committed {
                SourceUseRole::Conversion
            } else {
                SourceUseRole::Attempted
            };
            if let Some(document) = selected.projected_payload(entries, role)? {
                proof.add(document);
                applied += usize::from(committed);
            }
        }
        if applied != evidence.applied_documents().count() {
            return Err(ExportAccountingError::UnobservedFailure.into());
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "vehicle_structure_binding_tests.rs"]
mod tests;
