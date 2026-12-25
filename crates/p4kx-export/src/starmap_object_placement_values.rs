// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, ArchiveWatch, Build, CancelToken, EvidenceStatus};

use super::{
    StarmapObjectPlacement, StarmapObjectPlacementStatus, StarmapPlacement, coverage,
    object_placements,
};
use crate::catalog_queries::{
    ArchiveValuesOnly, CatalogRecordSelection, DatasetAvailability, ValueSelection,
};
use crate::catalog_query_session;
use crate::catalog_read::original;
use crate::export_archive_health;
use crate::starmap_containers::Placements;
use crate::{CatalogError, Kind, StarmapTraversalBudget};

/// Observed system traversal outcomes without a dependency assessment.
#[derive(Debug)]
#[non_exhaustive]
pub struct StarmapObjectPlacementObservations {
    /// Canonical system roots considered.
    pub systems: usize,
    /// Occurrences whose descriptor could not be opened or parsed.
    pub unreadable_containers: usize,
    /// Occurrences with no matching container in the observed directory.
    pub missing_containers: usize,
    /// Malformed or stopped Child placement operations.
    pub malformed_children: usize,
    /// Whether an Archive directory problem affected root selection.
    pub directory_issue: bool,
    /// Whether descriptor selection, reading or projection failed.
    pub descriptor_failure: bool,
    /// Whether traversal stopped before every required route was resolved.
    pub routes_interrupted: bool,
    /// Source and dependency checks skipped for this traversal.
    pub evidence: EvidenceStatus,
}

impl StarmapObjectPlacementObservations {
    fn observe(archive: &Archive, placements: &Placements) -> Self {
        let counts = placements.counts;
        let descriptor_failure = placements
            .ledger
            .entries
            .iter()
            .any(|entry| entry.kind == Kind::StarmapObjects && entry.disposition.failed());
        Self {
            systems: counts.systems,
            unreadable_containers: counts.unreadable,
            missing_containers: counts.missing,
            malformed_children: counts.malformed,
            directory_issue: export_archive_health::inventory(archive).is_some(),
            descriptor_failure,
            routes_interrupted: descriptor_failure
                || placements.placement_routes_incomplete
                || !coverage::descriptor_inventory_complete(&placements.ledger)
                || counts.missing != counts.verified_missing,
            evidence: EvidenceStatus::Unassessed,
        }
    }

    const fn admits_rows(&self) -> bool {
        !self.directory_issue
            && !self.descriptor_failure
            && !self.routes_interrupted
            && self.unreadable_containers == 0
            && self.malformed_children == 0
    }
}

/// Placement of one physically selected Starmap Record without field attribution.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct StarmapObjectPlacementValues {
    /// Build of the watched Archive.
    pub build: Option<Build>,
    /// Requested physical Record index.
    pub record_index: u32,
    /// Presence of the object source declaration.
    pub availability: DatasetAvailability,
    /// Physical selection and placement outcome.
    pub status: StarmapObjectPlacementStatus,
    /// One row for a resolved selection, including ambiguous and unplaced objects.
    pub rows: Vec<StarmapPlacement>,
    /// Physical Record selection diagnostics.
    pub selection: ValueSelection,
    /// System walk outcomes when the Record was admitted.
    pub traversal: Option<StarmapObjectPlacementObservations>,
    /// Source and dependency checks skipped for this result.
    pub evidence: EvidenceStatus,
}

/// Canonically ordered Starmap placements without field attribution.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct StarmapObjectPlacementsValues {
    /// Build of the watched Archive.
    pub build: Option<Build>,
    /// Presence of the object source declaration.
    pub availability: DatasetAvailability,
    /// Selected physical owners in GUID and Record order.
    pub rows: Vec<StarmapObjectPlacement>,
    /// Physical Record selection diagnostics.
    pub selection: ValueSelection,
    /// System walk outcomes when any Record was admitted.
    pub traversal: Option<StarmapObjectPlacementObservations>,
    /// Source and dependency checks skipped for this result.
    pub evidence: EvidenceStatus,
}

impl ArchiveValuesOnly<'_> {
    /// Resolves one physical Starmap object across all canonical system roots.
    ///
    /// # Errors
    /// Returns input, Archive mutation or cancellation errors.
    pub fn read_starmap_object_placement(
        &self,
        record_index: u32,
        budget: StarmapTraversalBudget,
        cancel: Option<&CancelToken>,
    ) -> Result<StarmapObjectPlacementValues, CatalogError> {
        let batch = self.read_starmap_object_placements(
            CatalogRecordSelection::RecordIndex(record_index),
            budget,
            cancel,
        )?;
        let complete = batch.selection.unreadable_headers.is_empty()
            && batch.selection.unreadable_bodies.is_empty()
            && batch
                .traversal
                .as_ref()
                .is_none_or(StarmapObjectPlacementObservations::admits_rows);
        let (status, rows) = object_placements::single(batch.rows, complete)?;
        Ok(StarmapObjectPlacementValues {
            build: batch.build,
            record_index,
            availability: batch.availability,
            status,
            rows,
            selection: batch.selection,
            traversal: batch.traversal,
            evidence: batch.evidence,
        })
    }

    /// Joins selected physical objects against one shared traversal of the system roots.
    /// An incomplete traversal yields no rows because another route could change any placement.
    ///
    /// # Errors
    /// Returns input, Archive mutation or cancellation errors.
    pub fn read_starmap_object_placements(
        &self,
        selection: CatalogRecordSelection,
        budget: StarmapTraversalBudget,
        cancel: Option<&CancelToken>,
    ) -> Result<StarmapObjectPlacementsValues, CatalogError> {
        catalog_query_session::checkpoint(cancel)?;
        let watch = ArchiveWatch::new(self.archive);
        original::with_entry_values(self.archive, |capture| {
            let batch = object_placements::read(
                self.archive,
                capture,
                selection,
                budget,
                cancel,
                |archive, placements| {
                    let observed = StarmapObjectPlacementObservations::observe(archive, placements);
                    Ok((observed.admits_rows(), observed))
                },
            )?;
            watch.check()?;
            catalog_query_session::checkpoint(cancel)?;
            Ok(StarmapObjectPlacementsValues {
                build: self.archive.build().cloned(),
                availability: batch.availability,
                rows: batch.rows,
                selection: ValueSelection::physical(batch.record_coverage),
                traversal: batch.traversal,
                evidence: EvidenceStatus::Unassessed,
            })
        })
    }
}
