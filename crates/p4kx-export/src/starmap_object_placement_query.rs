// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, ArchiveWatch, Build, CancelToken, ProvenanceMode, SourceInventory};

use crate::catalog_queries::starmap_name_owners;
use crate::catalog_queries::{CatalogRecordCoverage, CatalogRecordSelection};
use crate::catalog_query_session;
use crate::catalog_read::original::{self, EntryCapture};
use crate::catalog_table::DatasetAvailability;
use crate::catalog_v3::starmap_placement::StarmapPlacement;
use crate::export_archive_health;
use crate::export_entry_counts::ExportEntryCounts;
use crate::export_health_entries;
use crate::starmap::ObjectPlacement;
use crate::starmap_containers::Placements;
use crate::{CatalogError, ExportAccountingError, Kind, StarmapTraversalBudget};

/// Outcome of selecting a physical Starmap Record and resolving its world placement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StarmapObjectPlacementStatus {
    /// The complete Record selection admits no object at this index.
    NotAdmitted,
    /// The selected definition or placement routes could not be established completely.
    Unavailable,
    /// The admitted object has no observed placement in the complete traversal.
    Unplaced,
    /// The complete traversal established one canonical placement.
    Placed,
    /// Two routes place the object at incompatible world positions.
    Ambiguous,
}

/// Coverage of the canonical system root and descriptor traversal.
#[derive(Debug)]
#[non_exhaustive]
pub struct StarmapObjectPlacementCoverage {
    /// Whether the original Archive directory establishes the complete root inventory.
    pub directory_complete: bool,
    /// Whether all required descriptor selections and source enumeration completed.
    pub descriptor_inventory_complete: bool,
    /// Whether all discovered routes were traversable within the selected allowance.
    pub routes_complete: bool,
    /// Number of canonical system roots considered.
    pub systems: usize,
    /// Occurrences with an unavailable or unparseable container body.
    pub unreadable_containers: usize,
    /// Missing references whose absence a complete source lookup proved.
    pub verified_missing_containers: usize,
    /// Missing references whose absence could not be established completely.
    pub unverified_missing_containers: usize,
    /// Malformed or stopped Child placement operations.
    pub malformed_children: usize,
    /// Physical and authored Entry outcomes counted by the canonical Entry health compiler.
    pub source_entries: ExportEntryCounts,
}

impl StarmapObjectPlacementCoverage {
    /// Whether placement and further matching occurrences can be decided.
    #[must_use]
    pub const fn is_complete(&self) -> bool {
        self.directory_complete
            && self.descriptor_inventory_complete
            && self.routes_complete
            && self.unreadable_containers == 0
            && self.unverified_missing_containers == 0
            && self.malformed_children == 0
            && self.source_entries.failed_required_reads == 0
            && self.source_entries.failed_projections == 0
            && self.source_entries.failed_dependencies == 0
            && self.source_entries.failed_selection_candidates == 0
    }

    pub(super) fn measure(
        archive: &Archive,
        placements: &mut Placements,
    ) -> Result<Self, CatalogError> {
        let ledger = std::mem::take(&mut placements.ledger);
        let counts = placements.counts;
        let entries = export_health_entries::compile(ledger.entries)?;
        Ok(Self {
            directory_complete: export_archive_health::inventory(archive).is_none(),
            descriptor_inventory_complete: !ledger
                .incomplete_inventories
                .contains(&Kind::StarmapObjects),
            routes_complete: !placements.placement_routes_incomplete,
            systems: counts.systems,
            unreadable_containers: counts.unreadable,
            verified_missing_containers: counts.verified_missing,
            unverified_missing_containers: counts
                .missing
                .checked_sub(counts.verified_missing)
                .ok_or(ExportAccountingError::ConflictingSourceDatum)?,
            malformed_children: counts.malformed,
            source_entries: export_health_entries::counts(Kind::StarmapObjects, &entries.sources)?,
        })
    }
}

/// Canonical placement for one physically selected Starmap Record.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct StarmapObjectPlacementSnapshot {
    /// Build metadata present in the watched Archive.
    pub build: Option<Build>,
    /// Requested physical Record index in the selected Build.
    pub record_index: u32,
    /// Availability of the canonical object source declaration.
    pub availability: DatasetAvailability,
    /// Outcome of the selected Record and the placement join.
    pub status: StarmapObjectPlacementStatus,
    /// One canonical row for a conclusive admitted Record, including null placement cells.
    pub rows: Vec<StarmapPlacement>,
    /// Coverage of the physically selected Record.
    pub record_coverage: CatalogRecordCoverage,
    /// Coverage of the placement traversal when the Record was admitted.
    pub traversal: Option<StarmapObjectPlacementCoverage>,
    /// Empty source and use registers for the marker-only read.
    pub source_inventory: SourceInventory,
}

/// Reads canonical world placement for one physical Starmap Record.
/// The GUID joins against every canonical system root in catalog traversal order.
///
/// # Errors
/// Returns an error for unreadable DataForge input, cancellation, Archive changes or contradictory evidence.
pub fn read_starmap_object_placement(
    archive: &Archive,
    record_index: u32,
    budget: StarmapTraversalBudget,
    cancel: Option<&CancelToken>,
) -> Result<StarmapObjectPlacementSnapshot, CatalogError> {
    let batch = read_starmap_object_placements(
        archive,
        CatalogRecordSelection::RecordIndex(record_index),
        budget,
        cancel,
    )?;
    let complete = batch.is_complete();
    let (status, rows) = single(batch.rows, complete)?;
    Ok(StarmapObjectPlacementSnapshot {
        build: batch.build,
        record_index,
        availability: batch.availability,
        status,
        rows,
        record_coverage: batch.record_coverage,
        traversal: batch.traversal,
        source_inventory: batch.source_inventory,
    })
}

pub(super) fn single(
    mut rows: Vec<StarmapObjectPlacement>,
    complete: bool,
) -> Result<(StarmapObjectPlacementStatus, Vec<StarmapPlacement>), CatalogError> {
    match rows.pop() {
        Some(selected) if rows.is_empty() => Ok((selected.status, vec![selected.row])),
        Some(_) => Err(ExportAccountingError::ConflictingSourceDatum.into()),
        None if complete => Ok((StarmapObjectPlacementStatus::NotAdmitted, Vec::new())),
        None => Ok((StarmapObjectPlacementStatus::Unavailable, Vec::new())),
    }
}

/// One physical object and the result of joining its GUID to the system routes.
#[derive(Debug)]
#[non_exhaustive]
pub struct StarmapObjectPlacement {
    /// Placed, ambiguous or unplaced within the complete traversal.
    pub status: StarmapObjectPlacementStatus,
    /// Canonical row including null placement cells.
    pub row: StarmapPlacement,
}

/// Selected Starmap placements in canonical GUID and physical Record order.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct StarmapObjectPlacementsSnapshot {
    /// Build metadata present in the watched Archive.
    pub build: Option<Build>,
    /// Availability of the canonical object source declaration.
    pub availability: DatasetAvailability,
    /// One row per readable selected object when the system traversal is complete.
    pub rows: Vec<StarmapObjectPlacement>,
    /// Coverage of the requested physical Records.
    pub record_coverage: CatalogRecordCoverage,
    /// Coverage of the common system walk, omitted when no object was admitted.
    pub traversal: Option<StarmapObjectPlacementCoverage>,
    /// Empty source and use registers for this marker-only query.
    pub source_inventory: SourceInventory,
}

impl StarmapObjectPlacementsSnapshot {
    /// Whether owner selection and all required system routes are conclusive.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.record_coverage.unreadable_headers.is_empty()
            && self.record_coverage.unreadable_bodies.is_empty()
            && self.record_coverage.incomplete_fields.is_empty()
            && self
                .traversal
                .as_ref()
                .is_none_or(StarmapObjectPlacementCoverage::is_complete)
    }
}

/// Joins selected physical objects against one shared traversal of the canonical system roots.
/// An incomplete traversal yields no rows, since another route could change any placement.
///
/// # Errors
/// Returns input, evidence, Archive mutation or cancellation errors.
pub fn read_starmap_object_placements(
    archive: &Archive,
    selection: CatalogRecordSelection,
    budget: StarmapTraversalBudget,
    cancel: Option<&CancelToken>,
) -> Result<StarmapObjectPlacementsSnapshot, CatalogError> {
    catalog_query_session::checkpoint(cancel)?;
    let watch = ArchiveWatch::new(archive);
    original::with_entry_capture_mode(archive, ProvenanceMode::MarkersOnly, |capture| {
        let batch = read(
            archive,
            capture,
            selection,
            budget,
            cancel,
            |archive, placements| {
                let coverage = StarmapObjectPlacementCoverage::measure(archive, placements)?;
                Ok((coverage.is_complete(), coverage))
            },
        )?;
        let source_inventory = capture
            .source_uses()
            .finish_with(|| catalog_query_session::checkpoint(cancel))?;
        watch.check()?;
        catalog_query_session::checkpoint(cancel)?;
        Ok(StarmapObjectPlacementsSnapshot {
            build: archive.build().cloned(),
            availability: batch.availability,
            rows: batch.rows,
            record_coverage: batch.record_coverage,
            traversal: batch.traversal,
            source_inventory,
        })
    })
}

pub(super) struct Batch<Traversal> {
    pub(super) availability: DatasetAvailability,
    pub(super) record_coverage: CatalogRecordCoverage,
    pub(super) rows: Vec<StarmapObjectPlacement>,
    pub(super) traversal: Option<Traversal>,
}

pub(super) fn read<Traversal>(
    archive: &Archive,
    capture: &EntryCapture<'_>,
    selection: CatalogRecordSelection,
    budget: StarmapTraversalBudget,
    cancel: Option<&CancelToken>,
    measure: impl FnOnce(&Archive, &mut Placements) -> Result<(bool, Traversal), CatalogError>,
) -> Result<Batch<Traversal>, CatalogError> {
    let mut owners = Vec::new();
    let survey = starmap_name_owners::visit(archive, capture, selection, cancel, |index, name| {
        let guid = name
            .guid
            .value()
            .copied()
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        owners.push((index, guid));
        Ok(())
    })?;
    let mut batch = Batch {
        availability: survey.availability,
        record_coverage: survey.coverage,
        rows: Vec::new(),
        traversal: None,
    };
    if owners.is_empty() {
        return Ok(batch);
    }
    crate::guid_text::sort_by_guid(&mut owners, |(_, guid)| *guid);
    let mut guids: Vec<_> = owners.iter().map(|(_, guid)| guid.get()).collect();
    guids.sort_unstable();
    guids.dedup();
    let mut placements =
        Placements::read_for_placement_records(archive, cancel, budget, capture, &guids)?;
    let (admit_rows, traversal) = measure(archive, &mut placements)?;
    batch.traversal = Some(traversal);
    if !admit_rows {
        return Ok(batch);
    }
    batch
        .rows
        .try_reserve(owners.len())
        .map_err(CatalogError::SourceUseAllocation)?;
    for (index, guid) in owners {
        catalog_query_session::checkpoint(cancel)?;
        let placement = ObjectPlacement::select(guid, &placements);
        let status = if placement.position.is_some() {
            StarmapObjectPlacementStatus::Placed
        } else if placements.is_ambiguous(guid.get()) {
            StarmapObjectPlacementStatus::Ambiguous
        } else {
            StarmapObjectPlacementStatus::Unplaced
        };
        let row = StarmapPlacement::from_placement(index, guid, placement, &survey.origins)?;
        batch.rows.push(StarmapObjectPlacement { status, row });
    }
    Ok(batch)
}
