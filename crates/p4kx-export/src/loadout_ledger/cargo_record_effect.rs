// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ops::ControlFlow;

use p4kx_assembly::{
    LoadoutPathOperation, RecordLoadoutEffect, RecordPortSelection, RecordPortTarget,
};
use p4kx_extraction::{CancelToken, FieldOrigin};

use super::vehicle_stage::PendingVehicle;
use super::{Capture, State};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_query_session::checkpoint;
use crate::catalog_read::original::AuthoredEntryPath;
use crate::{CatalogError, ExportAccountingError};

impl Capture<'_> {
    pub(super) fn observe_cargo_record_effect(
        &self,
        effect: &RecordLoadoutEffect<'_>,
    ) -> ControlFlow<()> {
        if self.stopped() {
            return self.fail(CatalogError::Cancelled);
        }
        match self.stage_cargo_record_effect(effect) {
            Ok(()) => ControlFlow::Continue(()),
            Err(error) => self.fail(error),
        }
    }

    fn stage_cargo_record_effect(
        &self,
        effect: &RecordLoadoutEffect<'_>,
    ) -> Result<(), CatalogError> {
        let (owner, previous, winner, declared) = match effect {
            RecordLoadoutEffect::Override {
                owner_record_index,
                displaced,
                winner,
                ..
            } => (*owner_record_index, displaced, winner, false),
            RecordLoadoutEffect::SuppressDefault {
                owner_record_index,
                declared,
                winner,
            } => (*owner_record_index, declared, winner, true),
            _ => return Ok(()),
        };
        if !previous.name().eq_ignore_ascii_case(winner.name()) {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let mut state = self.lock()?;
        if !state.proofs.contains(&owner) {
            return Err(ExportAccountingError::MissingFieldInspection.into());
        }
        let empty_target = match winner.target() {
            RecordPortTarget::Empty if winner.xml_use().is_none() => winner
                .name_proof()
                .and_then(|path| state.paths.empty_target(path))
                .cloned(),
            _ => None,
        };
        let bound_target = empty_target.is_some()
            || matches!(
                winner.target(),
                RecordPortTarget::Reference(_) | RecordPortTarget::Class(_)
            );
        let mut includes = Vec::new();
        let previous = selected_port(&state, previous, &mut includes)?;
        let winner = selected_port(&state, winner, &mut includes)?;
        if declared
            && let Some(previous) = &previous
            && previous.record_owner()? != owner
        {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let pending = state
            .vehicles
            .pending
            .as_mut()
            .ok_or(ExportAccountingError::UnobservedFailure)?;
        pending.cargo_empty_targets.extend(empty_target);
        pending.cargo_choices_incomplete |= !bound_target || previous.is_none() || winner.is_none();
        pending.cargo_port_selectors.extend(includes);
        pending
            .cargo_port_selectors
            .extend([previous, winner].into_iter().flatten());
        drop(state);
        Ok(())
    }
}

fn selected_port(
    state: &State,
    operand: &RecordPortSelection<'_>,
    includes: &mut Vec<AuthoredEntryPath>,
) -> Result<Option<AuthoredEntryPath>, CatalogError> {
    let Some(path) = operand.name_proof() else {
        return Ok(None);
    };
    if path.value() != operand.name()
        || path
            .selection()
            .map(p4kx_assembly::LoadoutSelection::operation)
            != Some(LoadoutPathOperation::PortName)
    {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    }
    let selected = state.paths.get(path)?;
    if let Some(usage) = operand.xml_use() {
        let operation = selected
            .xml_operation()
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let route = state.graph.selected_xml_use(usage, operation)?;
        includes.extend_from_slice(route.paths());
    }
    Ok(Some(selected))
}

impl PendingVehicle {
    pub(super) fn cargo_membership(
        &self,
        input: &OriginalCatalogInput<'_, '_>,
        cancel: Option<&CancelToken>,
    ) -> Result<FieldOrigin, CatalogError> {
        let mut selectors = Vec::new();
        let mut complete = !self.cargo_choices_incomplete;
        for proof in &self.cargo_port_selectors {
            checkpoint(cancel)?;
            proof.check_input(input)?;
            let (observed, bound) = proof.selector_inputs()?;
            complete &= bound;
            selectors.extend(observed);
        }
        let uses = &input.origins().uses;
        let selection = uses.origin(&selectors, complete);
        if self.cargo_empty_targets.is_empty() {
            return Ok(selection);
        }
        Ok(uses.origin_with_origins(
            std::iter::once(&selection).chain(&self.cargo_empty_targets),
            true,
        )?)
    }
}
