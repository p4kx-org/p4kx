// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, EvidenceMode, SourceUses, SourceValue};

use super::Item;
use crate::CatalogError;

/// Confirms that the original archive has no eligible physical vehicle Records.
pub(crate) fn no_vehicle_sources(
    forge: &p4kx_extraction::DataForge<'_>,
    cancel: Option<&CancelToken>,
) -> Result<bool, CatalogError> {
    for record in forge.records() {
        crate::catalog_query_session::checkpoint(cancel)?;
        match crate::entity_selection::select_family_observed(
            &record,
            crate::Kind::Ships,
            |_, _| {},
        ) {
            Ok(Some(crate::entity_selection::Selected::Entity(crate::Kind::Ships))) | Err(_) => {
                return Ok(false);
            }
            _ => {}
        }
    }
    Ok(true)
}

pub(crate) fn mount_scope_observed(
    forge: &p4kx_extraction::DataForge<'_>,
    coverage: &crate::default_mount_editability::DefaultMountCoverage,
    cancel: Option<&CancelToken>,
) -> Result<bool, CatalogError> {
    Ok(coverage.vehicle_records > 0 || no_vehicle_sources(forge, cancel)?)
}

/// Applies mounts observed in the selected vehicle scope to their physical Item rows.
pub(crate) fn attach_default_mounts(
    items: &mut [Item<'_>],
    mounts: &mut crate::default_mount_editability::DefaultMountIndex,
    uses: &SourceUses,
    cancel: Option<&CancelToken>,
) -> Result<(), CatalogError> {
    for item in items {
        crate::catalog_query_session::checkpoint(cancel)?;
        let header = item.source.source();
        let index = header
            .record_index
            .value()
            .copied()
            .ok_or(crate::ExportAccountingError::MissingFieldInspection)?;
        item.default_mount_editability = match uses.evidence_mode() {
            EvidenceMode::Checked => {
                let identity = uses.origin_with_origins(
                    [header.record_index.origin(), header.guid.origin()],
                    true,
                )?;
                mounts.take_full(index, item.identity.guid, uses, &identity)?
            }
            EvidenceMode::ValuesOnly => {
                let mounts = mounts.take_values(index, item.identity.guid)?;
                uses.value(SourceValue::Present(mounts), &[], false)
            }
        }
        .map(Box::new);
    }
    Ok(())
}
