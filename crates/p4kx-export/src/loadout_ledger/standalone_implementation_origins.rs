// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, FieldOrigin, SourcedValue};

use super::PendingVehicle;
use crate::catalog_read::original::{EntryCapture, VehicleCaller};
use crate::ship_base::Implementation;
use crate::{CatalogError, ExportAccountingError};

pub(crate) struct ImplementationOrigins {
    pub(crate) file: FieldOrigin,
    pub(crate) modification: FieldOrigin,
}

pub(super) fn take(
    pending: &mut PendingVehicle,
    implementation: Option<&Implementation>,
    capture: &EntryCapture<'_>,
    archive: &Archive,
) -> Result<Option<Box<ImplementationOrigins>>, CatalogError> {
    let Some(implementation) = implementation else {
        return Ok(None);
    };
    let selected = pending
        .selected
        .as_mut()
        .ok_or(ExportAccountingError::UnobservedFailure)?;
    let modification = modification(
        &selected.caller,
        &pending.operands.modification,
        implementation.modification.as_deref(),
        capture,
    )?;
    let file = match selected.base_path.take() {
        Some(path) => path.finish(capture, archive)?,
        None => capture.source_uses().origin(&[], false),
    };
    Ok(Some(Box::new(ImplementationOrigins { file, modification })))
}

fn modification(
    caller: &VehicleCaller,
    operand: &SourcedValue<bool>,
    emitted: Option<&str>,
    capture: &EntryCapture<'_>,
) -> Result<FieldOrigin, CatalogError> {
    let Some(proof) = caller.modification() else {
        if emitted.is_some() || operand.value() == Some(&true) {
            return Err(ExportAccountingError::UnobservedFailure.into());
        }
        return Ok(operand.origin().clone());
    };
    let text = proof.as_str();
    if (!text.is_empty()).then_some(text) != emitted {
        return Err(ExportAccountingError::ConflictingSourceDatum.into());
    }
    let original = proof.retain_in(capture)?;
    let (inputs, complete) = original.contributions();
    let sources = capture.source_uses();
    let authored = sources.origin(inputs, complete);
    Ok(sources.origin_with_origins([operand.origin(), &authored], true)?)
}
