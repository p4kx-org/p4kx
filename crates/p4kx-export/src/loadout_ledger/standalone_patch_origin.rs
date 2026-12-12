// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{LoadoutFileObservation, VehicleImplementation};
use p4kx_extraction::{FieldOrigin, SourceUseRole};

use super::{Contributions, PendingVehicle};
use crate::catalog_read::original::{EntryCapture, VehicleCaller, VehicleFileSelection};
use crate::{CatalogError, ExportAccountingError};

pub(super) fn read(
    pending: &PendingVehicle,
    caller: &VehicleCaller,
    capture: &EntryCapture<'_>,
    implementation: &VehicleImplementation,
) -> Result<Option<Box<FieldOrigin>>, CatalogError> {
    let Some((operation, site)) = implementation.explicit_patch_source() else {
        return Ok(None);
    };
    let modification = caller
        .modification()
        .ok_or(ExportAccountingError::UnobservedFailure)?;
    let (inputs, _) = modification.selector_inputs()?;
    // Base candidates and competing Modification names are outside this selected-path proof.
    let mut contributions = Contributions::new(inputs, false);
    let authored = file(pending, caller, site.file())?;
    for role in [SourceUseRole::Payload, SourceUseRole::Conversion] {
        contributions.add(authored.site(capture, site, role)?);
    }
    let patch = file(pending, caller, operation)?;
    contributions.add(patch.attempt(capture, None, false)?);
    contributions.add(
        patch
            .projected_payload(capture, SourceUseRole::Selector)?
            .ok_or(ExportAccountingError::UnobservedFailure)?,
    );
    Ok(Some(Box::new(contributions.origin(capture.source_uses()))))
}

fn file<'pending>(
    pending: &'pending PendingVehicle,
    caller: &VehicleCaller,
    operation: &LoadoutFileObservation,
) -> Result<&'pending VehicleFileSelection, CatalogError> {
    pending
        .files
        .iter()
        .find(|file| file.matches(operation, caller))
        .ok_or_else(|| ExportAccountingError::UnobservedFailure.into())
}
