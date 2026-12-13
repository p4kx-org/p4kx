// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, FieldOrigin};

use super::PendingVehicle;
use crate::catalog_read::original::EntryCapture;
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
    let modification = super::super::vehicle_capture::modification_origin(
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
