// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io;

use p4kx_export::catalog_queries::{CatalogRecordSelection, DatasetAvailability, starmap};
use p4kx_export::{CatalogError, StarmapTraversalBudget};
use p4kx_extraction::Archive;

use super::expectation::ExpectedLocations;
use super::{TestResult, cold, compare, print_line, require_marker_inventory};
use crate::real_archive_catalog_table_parity::OrderedPlacementEvidence;

pub(super) const LOCATIONS: [&str; 2] = [
    "/placements/locationInstances",
    "/placements/locationPhysicsGrids",
];
const OBJECTS: [&str; 1] = ["/placements/starmapPlacements"];

#[test]
#[ignore = "same Build: configure the complete Normal Full producer and revision"]
fn installed_all_location_placements_match_complete_catalog() -> TestResult {
    compare(LOCATIONS, locations, "placement", "locationAllExpected")
}

#[test]
#[ignore = "isolated SDK visit: configure the verified location and grid claim"]
fn installed_all_location_placements_cold_query() -> TestResult {
    cold(
        |archive| Ok(locations(archive)?.claim()),
        "P4KX_LOCATION_ALL_EXPECTED",
        "locationAllObserved",
    )
}

#[test]
#[ignore = "same Build: configure the complete Normal Full producer and revision"]
fn installed_all_starmap_placements_match_complete_catalog() -> TestResult {
    compare(OBJECTS, objects, "placement", "starmapAllExpected")
}

#[test]
#[ignore = "isolated SDK query: configure the verified Starmap claim"]
fn installed_all_starmap_placements_cold_query() -> TestResult {
    cold(
        |archive| Ok(objects(archive)?.claim()),
        "P4KX_STARMAP_ALL_EXPECTED",
        "starmapAllObserved",
    )
}

fn locations(archive: &Archive) -> TestResult<OrderedPlacementEvidence<2>> {
    read_locations(archive, &ExpectedLocations::Positive)
}

pub(super) fn read_locations(
    archive: &Archive,
    expected: &ExpectedLocations,
) -> TestResult<OrderedPlacementEvidence<2>> {
    let mut evidence = OrderedPlacementEvidence::new()?;
    let mut visited = 0_usize;
    let summary = starmap::visit_location_placements(archive, None, |row| {
        evidence
            .append(0, row)
            .map_err(|error| CatalogError::Write(io::Error::other(error.to_string())))?;
        visited += 1;
        Ok(())
    })?;
    require_location_coverage(archive, &summary, visited, expected)?;
    let mut previous = None;
    for grid in &summary.location_physics_grids {
        let owner = grid.container.value().ok_or("missing grid container")?;
        if previous.is_some_and(|last| last >= owner) || grid.descriptor.value().is_none() {
            return Err("duplicate or unordered physical grid, or missing descriptor".into());
        }
        previous = Some(owner);
        evidence.append(1, grid.as_ref())?;
    }
    print_line(&format!(
        "Complete location SDK roots={} instances={visited} grids={}",
        summary.roots.len(),
        summary.location_physics_grids.len()
    ));
    Ok(evidence)
}

fn require_location_coverage(
    archive: &Archive,
    summary: &starmap::LocationPlacementVisitSummary,
    visited: usize,
    expected: &ExpectedLocations,
) -> TestResult {
    let inventory = &summary.root_inventory;
    require_marker_inventory(&inventory.source_inventory)?;
    if archive.build().is_none()
        || inventory.build.as_ref() != archive.build()
        || !inventory.is_complete()
        || inventory.roots.is_empty()
        || inventory.roots.len() != summary.roots.len()
        || !expected.matches(visited)
        || summary.instances != visited
        || !matches!(summary.availability, DatasetAvailability::Available)
        || !matches!(
            summary.location_physics_availability,
            DatasetAvailability::Available
        )
        || summary.location_physics_grids.is_empty()
    {
        return Err("incomplete installed location root selection, instances or grids".into());
    }
    for (selected, root) in inventory.roots.iter().zip(&summary.roots) {
        require_marker_inventory(&root.source_inventory)?;
        let coverage = &root.coverage;
        if matches!(expected, ExpectedLocations::Empty(_)) {
            print_line(&format!(
                "Location coverage root={} attempted={} complete={} gridsComplete={} verifiedMissing={} unverifiedMissing={} unreadable={} malformed={}",
                root.root_entry_index,
                coverage.attempted_descriptors,
                coverage.is_complete(),
                root.grids_complete,
                coverage.verified_missing_containers,
                coverage.unverified_missing_containers,
                coverage.unreadable_containers,
                coverage.malformed_children,
            ));
        }
        if selected
            .selected_entry()
            .map(starmap::PhysicalEntryRef::entry_index)
            != Some(root.root_entry_index)
            || !coverage.is_complete()
            || !root.grids_complete
            || coverage.attempted_descriptors == 0
        {
            return Err(format!(
                "incomplete location root {} gridsComplete={} coverage={coverage:?}",
                root.root_entry_index, root.grids_complete
            )
            .into());
        }
    }
    if !summary.is_complete() {
        return Err("incomplete location visit".into());
    }
    expected.require_roots(summary.roots.iter().map(|root| {
        (
            root.root_entry_index,
            root.coverage.verified_missing_containers,
        )
    }))
}

fn objects(archive: &Archive) -> TestResult<OrderedPlacementEvidence<1>> {
    let snapshot = starmap::read_starmap_object_placements(
        archive,
        CatalogRecordSelection::All,
        StarmapTraversalBudget::new(),
        None,
    )?;
    require_marker_inventory(&snapshot.source_inventory)?;
    if archive.build().is_none()
        || snapshot.build.as_ref() != archive.build()
        || !snapshot.is_complete()
        || snapshot.rows.is_empty()
        || !matches!(snapshot.availability, DatasetAvailability::Available)
        || snapshot
            .traversal
            .as_ref()
            .is_none_or(|coverage| coverage.systems == 0)
    {
        return Err("incomplete installed Starmap owner or traversal inventory".into());
    }
    let mut evidence = OrderedPlacementEvidence::new()?;
    let mut previous = None;
    for placement in &snapshot.rows {
        let row = &placement.row;
        let index = *row
            .object_record_index()
            .value()
            .ok_or("missing physical Starmap index")?;
        let guid = row
            .object_guid()
            .value()
            .ok_or("missing Starmap GUID")?
            .get();
        let key = (guid.to_string(), index);
        if previous.as_ref().is_some_and(|last| last >= &key) {
            return Err("duplicate or unordered physical Starmap owner".into());
        }
        previous = Some(key);
        evidence.append(0, row)?;
    }
    print_line(&format!(
        "Complete Starmap SDK rows={}",
        snapshot.rows.len()
    ));
    Ok(evidence)
}
