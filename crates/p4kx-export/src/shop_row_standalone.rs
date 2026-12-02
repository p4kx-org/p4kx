// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, ArchiveWatch, CancelToken, ProvenanceMode};

use super::{
    NameInput, ShopRegistrySelection, ShopRowSnapshot, ShopRowsSnapshot, project, project_rows,
};
use crate::catalog_query_session::checkpoint;
use crate::{CatalogError, StarmapTraversalBudget};

/// Reads one physical shop with encryption markers using canonical registry, inventory and name joins.
/// A selected row without a registry location needs no DataForge or system traversal.
///
/// # Errors
/// Returns source-accounting, original input, cancellation or Archive change errors.
pub fn read_shop(
    archive: &Archive,
    selection: ShopRegistrySelection,
    budget: StarmapTraversalBudget,
    cancel: Option<&CancelToken>,
) -> Result<ShopRowSnapshot, CatalogError> {
    checkpoint(cancel)?;
    let watch = ArchiveWatch::new(archive);
    watch.check()?;
    let snapshot = project(
        archive,
        selection,
        budget,
        NameInput::Standalone,
        ProvenanceMode::MarkersOnly,
        cancel,
    )?;
    watch.check()?;
    checkpoint(cancel)?;
    Ok(snapshot)
}

/// Reads physical Shops with encryption markers in request order using one name and placement survey.
///
/// # Errors
/// Returns source-accounting, original input, cancellation or Archive change errors.
pub fn read_shops(
    archive: &Archive,
    selections: &[ShopRegistrySelection],
    budget: StarmapTraversalBudget,
    cancel: Option<&CancelToken>,
) -> Result<ShopRowsSnapshot, CatalogError> {
    checkpoint(cancel)?;
    let watch = ArchiveWatch::new(archive);
    watch.check()?;
    let snapshot = project_rows(
        archive,
        selections,
        budget,
        NameInput::Standalone,
        ProvenanceMode::MarkersOnly,
        cancel,
    )?;
    watch.check()?;
    checkpoint(cancel)?;
    Ok(snapshot)
}
