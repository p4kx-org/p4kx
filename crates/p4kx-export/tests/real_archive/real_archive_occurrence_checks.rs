// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::starmap::{
    self, ContainerPlacementCoverage, ContainerRootStatus, ContainerTraversalStatus,
    LocationPhysicsDescriptorSelection, LocationPhysicsDescriptorStatus, LocationPhysicsGrid,
    PhysicalEntryRef,
};
use p4kx_extraction::{Archive, SourcedValue};
use serde_json::Value;

use super::{TestResult, require_marker_inventory, wire_row};

pub(super) fn require_coverage(
    coverage: &ContainerPlacementCoverage,
    expected_missing: usize,
) -> TestResult {
    let expected = if expected_missing == 0 {
        ContainerTraversalStatus::Complete
    } else {
        ContainerTraversalStatus::VerifiedAbsences
    };
    if coverage.root != ContainerRootStatus::Selected
        || coverage.traversal != expected
        || coverage.missing_containers != expected_missing
        || coverage.verified_missing_containers != expected_missing
        || coverage.is_complete() != (expected_missing == 0)
    {
        return Err(format!(
            "expected {expected_missing} proven missing occurrences, got {coverage:?}"
        )
        .into());
    }
    Ok(())
}

pub(super) fn verify_grid_descriptor(
    archive: &Archive,
    container: &PhysicalEntryRef,
    grid: &LocationPhysicsGrid,
) -> TestResult<Value> {
    let descriptor = grid
        .descriptor
        .value()
        .ok_or("missing physical descriptor")?;
    if grid.container.value() != Some(container) {
        return Err("the selected grid belongs to a different physical container".into());
    }
    let direct = starmap::read_location_physics_descriptor(
        archive,
        LocationPhysicsDescriptorSelection::new(container.entry_index(), descriptor.entry_index()),
        None,
    )
    .map_err(|_| "read the exact location physics descriptor")?;
    require_marker_inventory(&direct.source_inventory)?;
    let wire = wire_row(grid)?;
    if direct.build.as_ref() != archive.build()
        || direct.status != LocationPhysicsDescriptorStatus::Read
        || direct.present.value() != Some(&true)
        || direct.descriptor.as_ref().and_then(SourcedValue::value) != Some(descriptor)
        || wire_row(
            direct
                .grid
                .as_deref()
                .ok_or("direct lookup returned no grid")?,
        )? != wire
    {
        return Err("the direct descriptor disagrees with its occurrence grid".into());
    }
    Ok(wire)
}
