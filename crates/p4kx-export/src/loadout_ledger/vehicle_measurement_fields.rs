// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{VehicleNumberDiagnostic, VehicleNumberUse};
use p4kx_extraction::SourceUseRole;

use super::super::Capture;
use super::super::vehicle_stage::Contributions;
use super::vehicle_field_binding::Binding;
use crate::catalog_read::original::{EntryCapture, RecordSubjectKey};
use crate::ship_base::DiagnosticOrigins;
use crate::{CatalogError, ExportAccountingError};

impl Capture<'_> {
    pub(super) fn number_field(
        &self,
        record_index: u32,
        field: VehicleNumberUse<'_>,
    ) -> Result<(), CatalogError> {
        let input = self
            .input
            .ok_or(ExportAccountingError::UnboundHealthSubject)?;
        let mut state = self.lock()?;
        let pending = state
            .vehicles
            .pending
            .as_ref()
            .ok_or(ExportAccountingError::UnobservedFailure)?;
        if pending.subject.key().map(RecordSubjectKey::index) != Some(record_index)
            || !pending.totals_seen
        {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let binding = Binding {
            state: &state,
            pending,
            entries: &EntryCapture::for_input(input),
        };
        let observed = observe(&binding, field)?;
        let metric = state
            .vehicles
            .pending
            .as_mut()
            .ok_or(ExportAccountingError::UnobservedFailure)?
            .measurements
            .get_or_insert_with(Box::default)
            .metric(field.metric())?;
        match observed {
            Diagnostic::Row(row) => metric.diagnostic(row),
            Diagnostic::Cleaned(operand) => metric.cleaned(operand),
        }
        drop(state);
        Ok(())
    }
}

enum Diagnostic {
    Row(DiagnosticOrigins),
    Cleaned(Contributions),
}

fn observe(
    binding: &Binding<'_, '_>,
    field: VehicleNumberUse<'_>,
) -> Result<Diagnostic, CatalogError> {
    let source = field.attribute();
    let mut operands = Contributions::default();
    let selected = binding
        .pending
        .selected
        .as_ref()
        .ok_or(ExportAccountingError::UnobservedFailure)?;
    operands.add(selected.caller.selection()?);
    if field.kind() == VehicleNumberDiagnostic::Cleaned {
        binding.attribute(source, SourceUseRole::Conversion, &mut operands)?;
        return Ok(Diagnostic::Cleaned(operands));
    }
    binding.attribute(source, SourceUseRole::Selector, &mut operands)?;
    let attribute = operands.origin(binding.entries.source_uses());
    let part = binding.with_operand(&attribute, field.part_name(), SourceUseRole::Payload)?;
    let raw = binding.with_operand(&attribute, source, SourceUseRole::Payload)?;
    let read = match field.kind() {
        VehicleNumberDiagnostic::Unreadable => None,
        VehicleNumberDiagnostic::Partial => {
            Some(binding.with_operand(&attribute, source, SourceUseRole::Conversion)?)
        }
        _ => return Err(ExportAccountingError::ConflictingSourceDatum.into()),
    };
    Ok(Diagnostic::Row(DiagnosticOrigins {
        part,
        attribute,
        raw,
        read,
    }))
}
