// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::mem;
use std::ops::ControlFlow;
use std::sync::Mutex;

use p4kx_assembly::{LoadoutFileObservation, LoadoutPath, LoadoutReadEvent, LoadoutReadObserver};
use p4kx_extraction::CancelToken;

use super::files;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_read::original::EntryDiagnosis;
use crate::export_entry_ledger::ArchiveEntryObservation;
use crate::export_evidence_lock;
use crate::export_ledger::{ExportLedger, SourceDisposition};
use crate::{CatalogError, ExportAccountingError, Kind};

/// Keeps physical vehicle file failures without building a path or dependency graph.
pub(crate) struct VehicleValueReads<'input> {
    input: &'input OriginalCatalogInput<'input, 'input>,
    cancel: Option<CancelToken>,
    state: Mutex<ReadState>,
}

#[derive(Default)]
struct ReadState {
    error: Option<CatalogError>,
    failures: ExportLedger,
}

impl<'input> VehicleValueReads<'input> {
    pub(crate) fn new(
        input: &'input OriginalCatalogInput<'input, 'input>,
        cancel: Option<&CancelToken>,
    ) -> Self {
        Self {
            input,
            cancel: cancel.cloned(),
            state: Mutex::default(),
        }
    }

    pub(crate) fn finish(&self) -> Result<ExportLedger, CatalogError> {
        let mut state = export_evidence_lock::lock(&self.state)?;
        if let Some(error) = state.error.take() {
            return Err(error);
        }
        Ok(mem::take(&mut state.failures))
    }

    fn failure(
        &self,
        event: &LoadoutReadEvent<'_, '_>,
    ) -> Result<Option<ArchiveEntryObservation>, CatalogError> {
        let (original, operation, (disposition, code)) = match event {
            LoadoutReadEvent::FileRead {
                observation,
                request,
                ..
            } => {
                if let Some(error) = files::read_stop(observation.read_outcome()) {
                    return Err(error);
                }
                self.validate(observation, request)?;
                files::attempted_file(self.input, observation)?;
                (
                    observation,
                    files::bytes_operation(observation.kind()),
                    files::read_status(observation.read_outcome()),
                )
            }
            LoadoutReadEvent::FileProjection {
                observation,
                request,
                ..
            } => {
                self.validate(observation, request)?;
                let outcome = observation
                    .projection_outcome()
                    .ok_or(ExportAccountingError::UnobservedFailure)?;
                (
                    observation,
                    files::operation(observation.kind()),
                    files::projection_status(outcome),
                )
            }
            _ => return Ok(None),
        };
        Ok(matches!(
            disposition,
            SourceDisposition::ReadFailed | SourceDisposition::ProjectionFailed
        )
        .then(|| {
            files::observed_file(
                original,
                Kind::Paints,
                operation,
                disposition,
                EntryDiagnosis::loadout(code),
            )
        }))
    }

    fn validate(
        &self,
        observation: &LoadoutFileObservation,
        request: &LoadoutPath,
    ) -> Result<(), CatalogError> {
        files::validate_input(self.input, observation)?;
        let source = observation.source();
        if source.archive_input_origin().is_none()
            || source.entry_origin().is_none() && source.identity().path != request.value()
        {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        Ok(())
    }
}

impl LoadoutReadObserver for VehicleValueReads<'_> {
    fn observe(&self, event: LoadoutReadEvent<'_, '_>) -> ControlFlow<()> {
        if self.cancel.as_ref().is_some_and(CancelToken::is_cancelled) {
            return ControlFlow::Break(());
        }
        let outcome = self.failure(&event);
        if matches!(outcome, Ok(None)) {
            return ControlFlow::Continue(());
        }
        let Ok(mut state) = export_evidence_lock::lock(&self.state) else {
            return ControlFlow::Break(());
        };
        match outcome {
            Ok(failure) => {
                state.failures.entries.extend(failure);
                ControlFlow::Continue(())
            }
            Err(error) => {
                state.error.get_or_insert(error);
                ControlFlow::Break(())
            }
        }
    }
}
