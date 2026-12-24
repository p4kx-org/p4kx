// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective access to physical shops, offline inventory definitions and resolution declarations.

use std::slice;

use p4kx_extraction::{
    Archive, ArchiveWatch, Build, CancelToken, EvidenceMode, EvidenceStatus, FieldOrigin,
    ProvenanceMode, SourceInventory,
};

use super::ArchiveValuesOnly;
use crate::catalog_query_session::checkpoint;
use crate::catalog_read::original::{
    EntryCapture, EntryReceipt, FailedEntryObservation, with_entry_capture_mode, with_entry_values,
};
pub use crate::catalog_read::original::{PhysicalEntryIdentity, PhysicalEntryRef};
use crate::catalog_table::DatasetAvailability;
pub use crate::contract_shops::{Shop, ShopItemGuids, ShopRegistryFields};
pub use crate::export_entry_counts::ExportEntryCounts;
use crate::shop_inventories::ShopInventoryTable;
pub use crate::shop_inventory_fields::{
    InventoryCollection, InventoryId, InventoryLine, InventoryLines, ShopInventoryFields,
};
pub use crate::shop_inventory_file::{ShopInventoryDefinition, ShopInventoryDocument};
pub use crate::shop_inventory_resolution::{
    InventoryCandidate, ResolutionStatus, ShopInventoryResolution,
};
pub use crate::shop_inventory_source::{
    JsonMember as ShopInventoryMember, JsonString as ShopInventoryString,
    JsonValue as ShopInventoryToken, ShopInventorySource,
};
pub use crate::shops::resolution_scope::{
    ShopInventoryResolutionCoverage, ShopInventoryResolutionSnapshot,
    ShopInventoryResolutionValues, ShopResolutionDiscovery, ShopResolutionSelection,
    read_shop_inventory_resolutions,
};
pub use crate::shops::row_query::{
    ShopNameCoverage, ShopRegistrySelection, ShopRowCoverage, ShopRowResult, ShopRowSnapshot,
    ShopRowVisitSummary, ShopRowsSnapshot, read_shop, read_shops, visit_shops, visit_shops_from,
};
use crate::{
    CatalogError, ExportAccountingError, ExportDiagnosticCode, ExportDiagnosticStage, Kind,
};
use crate::{export_health_entries, shop_inventories, starmap_index};

pub use super::shop_values::{
    ShopReadObservations, ShopRowValues, ShopRowsValues, ShopValueResult, ShopVisitValues,
};

/// Selects original shop inventory Entries in one Archive.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum ShopInventorySelection<'query> {
    /// All admitted offline inventory Entries.
    All,
    /// The Entry at this physical directory index.
    EntryIndex(u32),
    /// Every admitted physical Entry with the normalized Archive-relative path.
    ArchivePath(&'query str),
}

/// Observed coverage of the selected physical Entries and root directory.
#[derive(Debug)]
#[non_exhaustive]
pub struct ShopInventoryCoverage {
    /// Original directory evidence for the selected Entries and their discovery scope.
    pub directory: FieldOrigin,
    /// Read and projection outcomes for the selected Entries.
    pub entries: ExportEntryCounts,
    /// Read and projection failures in physical Entry order.
    pub failures: Vec<ShopInventoryFailure>,
}

/// The diagnosed failure of a selected original inventory file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ShopInventoryFailure {
    /// The physical directory index in the queried Archive.
    pub entry_index: u32,
    /// The failed source or projection stage.
    pub stage: ExportDiagnosticStage,
    /// The specific reason retained from the original operation.
    pub code: ExportDiagnosticCode,
}

/// Shop inventory definitions with original value and encryption markers.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct ShopInventorySnapshot {
    /// The Build identified by this Archive, when available.
    pub build: Option<Build>,
    /// Availability of the inventory definitions within the selection.
    pub availability: DatasetAvailability,
    /// Canonical rows in normalized path and physical Entry order.
    pub rows: Vec<ShopInventoryDefinition>,
    /// Empty source inventory for this marker-only query.
    pub source_inventory: SourceInventory,
    /// Exact coverage of the selected roots and bodies.
    pub coverage: ShopInventoryCoverage,
}

/// Offline inventory documents and physical read outcomes without source assessment.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct ShopInventoryValues {
    /// Archive build, when known.
    pub build: Option<Build>,
    /// Physical availability of the selected inventory files.
    pub availability: DatasetAvailability,
    /// Original documents ordered by normalized path and physical index.
    pub rows: Vec<ShopInventoryDefinition>,
    /// Observed Entry operations in the selection.
    pub entries: ExportEntryCounts,
    /// Read and projection failures in physical Entry order.
    pub failures: Vec<ShopInventoryFailure>,
    /// Field origins and dependency assessment were skipped.
    pub evidence: EvidenceStatus,
}

impl ArchiveValuesOnly<'_> {
    /// Reads selected inventory documents and typed fields without opening DataForge.
    ///
    /// # Errors
    /// Returns Archive-change, accounting, allocation or cancellation errors.
    pub fn read_shop_inventories(
        &self,
        selection: ShopInventorySelection<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<ShopInventoryValues, CatalogError> {
        self.read_inventory_values(cancel, |capture| {
            let (table, observed) = read_selection(self.archive, selection, capture, cancel)?;
            Ok(ShopInventoryValues {
                build: self.archive.build().cloned(),
                availability: table.availability,
                rows: table.rows,
                entries: observed.entries,
                failures: observed.failures,
                evidence: EvidenceStatus::Unassessed,
            })
        })
    }

    /// Resolves inventory declarations and physical targets without opening DataForge.
    ///
    /// # Errors
    /// Returns Archive-change, accounting, allocation or cancellation errors.
    pub fn read_shop_inventory_resolutions(
        &self,
        selection: ShopResolutionSelection<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<ShopInventoryResolutionValues, CatalogError> {
        self.read_inventory_values(cancel, |capture| {
            crate::shops::resolution_scope::values(self.archive, selection, capture, cancel)
        })
    }

    fn read_inventory_values<T>(
        &self,
        cancel: Option<&CancelToken>,
        read: impl FnOnce(&EntryCapture<'_>) -> Result<T, CatalogError>,
    ) -> Result<T, CatalogError> {
        checkpoint(cancel)?;
        let watch = ArchiveWatch::new(self.archive);
        watch.check()?;
        let snapshot = with_entry_values(self.archive, read);
        watch.check()?;
        checkpoint(cancel)?;
        snapshot
    }
}

fn selected<'archive>(
    archive: &'archive Archive,
    selection: ShopInventorySelection<'_>,
) -> (&'archive [p4kx_extraction::Entry], Option<String>) {
    match selection {
        ShopInventorySelection::All => (archive.entries(), None),
        ShopInventorySelection::EntryIndex(index) => {
            let entry = usize::try_from(index)
                .ok()
                .and_then(|index| archive.entries().get(index));
            (entry.map_or(&[][..], slice::from_ref), None)
        }
        ShopInventorySelection::ArchivePath(path) => {
            (archive.entries(), Some(starmap_index::key(path)))
        }
    }
}

/// Reads current offline inventory definitions directly from the original Archive.
///
/// Entry indices are local to the opened Archive. Archive paths ignore ASCII case and accept
/// either path separator. Unreadable or malformed selected Entries retain a row with a typed
/// document state. This query does not open DataForge or the shop registry.
///
/// # Errors
/// Returns an Archive-change, source-accounting or cancellation error.
pub fn read_shop_inventories(
    archive: &Archive,
    selection: ShopInventorySelection<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ShopInventorySnapshot, CatalogError> {
    checkpoint(cancel)?;
    let watch = ArchiveWatch::new(archive);
    watch.check()?;
    let snapshot = with_entry_capture_mode(archive, ProvenanceMode::MarkersOnly, |capture| {
        let (table, coverage) = read_selection(archive, selection, capture, cancel)?;
        let source_inventory = capture.source_uses().finish_with(|| checkpoint(cancel))?;
        Ok(ShopInventorySnapshot {
            build: archive.build().cloned(),
            availability: table.availability,
            rows: table.rows,
            source_inventory,
            coverage,
        })
    });
    watch.check()?;
    checkpoint(cancel)?;
    snapshot
}

fn read_selection(
    archive: &Archive,
    selection: ShopInventorySelection<'_>,
    capture: &EntryCapture<'_>,
    cancel: Option<&CancelToken>,
) -> Result<(ShopInventoryTable, ShopInventoryCoverage), CatalogError> {
    let (candidates, path) = selected(archive, selection);
    let (mut table, ledger, complete) =
        shop_inventories::read_definitions(archive, candidates, path.as_deref(), capture, cancel)?;
    let registry = capture.source_uses();
    let directory = if registry.evidence_mode() == EvidenceMode::Checked {
        let directory = selection_origin(archive, selection, candidates, capture, complete)?;
        if table.rows.is_empty() && !directory.source_set_complete() {
            table.availability = DatasetAvailability::Unavailable;
        }
        directory
    } else {
        let indexed =
            matches!(selection, ShopInventorySelection::EntryIndex(_)) && !candidates.is_empty();
        if table.rows.is_empty() && !indexed && archive.root_directory_entry_count().is_none() {
            table.availability = DatasetAvailability::Unavailable;
        }
        registry.origin(&[], false)
    };
    let evidence = export_health_entries::compile(ledger.entries)?;
    Ok((
        table,
        ShopInventoryCoverage {
            directory,
            entries: export_health_entries::counts(Kind::ShopInventories, &evidence.sources)?,
            failures: inventory_failures(&evidence.failed)?,
        },
    ))
}

fn inventory_failures(
    observations: &[FailedEntryObservation],
) -> Result<Vec<ShopInventoryFailure>, ExportAccountingError> {
    observations
        .iter()
        .map(|failure| {
            let index = failure
                .source
                .entry_index
                .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
            let entry_index =
                u32::try_from(index).map_err(|_| ExportAccountingError::CounterOverflow)?;
            Ok(ShopInventoryFailure {
                entry_index,
                stage: failure.stage,
                code: failure.code,
            })
        })
        .collect()
}

fn selection_origin(
    archive: &Archive,
    selection: ShopInventorySelection<'_>,
    candidates: &[p4kx_extraction::Entry],
    capture: &EntryCapture<'_>,
    complete: bool,
) -> Result<FieldOrigin, CatalogError> {
    let registry = capture.source_uses();
    let directory = match selection {
        ShopInventorySelection::EntryIndex(_) => {
            if let [entry] = candidates {
                let receipt = EntryReceipt::outer(capture, archive, entry)?;
                let reference = receipt.physical_reference(capture)?;
                let (sources, complete) = reference.contributions();
                return Ok(registry.origin(sources, complete));
            }
            registry.observe_root_directory_entry_count(archive)?
        }
        ShopInventorySelection::All | ShopInventorySelection::ArchivePath(_) => {
            registry.observe_root_directory_paths(archive)?
        }
    };
    Ok(registry.origin(directory.as_slice(), complete && directory.is_some()))
}
