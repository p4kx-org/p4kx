// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::StarmapTraversalBudget;
use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_export::catalog_queries::equipment::resource_topology::ResourceTopologyPlacementSnapshot;
use p4kx_export::catalog_queries::starmap::{
    self, ContainerPlacementCoverage, ContainerPlacementSelection, ContainerRootStatus,
    ContainerTraversalStatus, LocationPhysicsDescriptorSelection, LocationPhysicsDescriptorStatus,
};
use p4kx_extraction::{Archive, ProvenanceMode, SourcedValue};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    BoundMeasurement, OrderedPlacementEvidence, RowSelection, Table, TestResult,
    require_marker_inventory, wire_row, with_bound_measurement_from_producer,
};
use crate::real_archive_scoped_equipment_sdk::equipment_input::with_archive;
use crate::real_archive_verification::print_line;

#[path = "real_archive_complete_placements.rs"]
mod complete;

const PRODUCER: &str = "P4KX_PLACEMENT_CATALOG_PRODUCER_REVISION";

impl BoundMeasurement {
    pub(crate) fn verify_topology_placements(
        &self,
        root: u32,
        snapshot: &ResourceTopologyPlacementSnapshot,
    ) -> TestResult {
        let nodes = snapshot.placements.resource_network_nodes();
        let links = snapshot.placements.resource_network_link_bindings();
        let rooms = snapshot.placements.room_association_bindings();
        self.verify_placement_scope(
            [
                "/placements/resourceNetworkNodes",
                "/placements/resourceNetworkLinkBindings",
                "/placements/roomAssociationBindings",
            ],
            &[
                topology_table(
                    nodes.availability,
                    nodes.rows,
                    RowSelection::NetworkRoot(root),
                )?,
                topology_table(
                    links.availability,
                    links.rows,
                    RowSelection::BindingRoot(root),
                )?,
                topology_table(
                    rooms.availability,
                    rooms.rows,
                    RowSelection::BindingRoot(root),
                )?,
            ],
        )
    }

    fn verify_placement_scope(&self, paths: [&str; 3], tables: &[Table; 3]) -> TestResult {
        let report = self.verify_tables_with_retained_marker_origins(paths, tables)?;
        if report.rows.contains(&0) || report.source_uses == 0 || report.physical_sources == 0 {
            return Err(
                "a selected placement table or its retained origin evidence is empty".into(),
            );
        }
        for (path, count) in paths.into_iter().zip(report.rows) {
            print_line(&format!(
                "Scoped retained placement parity {path} rows={count}"
            ));
        }
        print_line(&format!(
            "Retained scoped placement sourceUses={} physicalSources={}",
            report.source_uses, report.physical_sources
        ));
        Ok(())
    }
}

fn topology_table<T: Serialize>(
    availability: DatasetAvailability,
    rows: &[T],
    selection: RowSelection,
) -> TestResult<Table> {
    Table::from_wire(
        availability,
        rows.iter().map(wire_row).collect::<TestResult<_>>()?,
        selection,
        ProvenanceMode::MarkersOnly,
    )
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Occurrence {
    root_entry_index: u32,
    child_node_indices: Vec<u32>,
    external_child_step_indices: Vec<usize>,
}

impl Occurrence {
    fn configured(name: &str) -> TestResult<Self> {
        let value = std::env::var(name)?;
        serde_json::from_str(&value)
            .map_err(|_| format!("configure {name} with one complete instanceId.value").into())
    }

    const fn selection(&self) -> ContainerPlacementSelection<'_> {
        ContainerPlacementSelection::ExactOccurrence {
            root_entry_index: self.root_entry_index,
            child_node_indices: self.child_node_indices.as_slice(),
            external_child_step_indices: self.external_child_step_indices.as_slice(),
        }
    }

    fn table(&self, row: &impl Serialize) -> TestResult<Table> {
        let wire = wire_row(row)?;
        if &Self::deserialize(occurrence_key(&wire)?)? != self {
            return Err("the SDK returned a different physical occurrence".into());
        }
        Table::from_wire(
            DatasetAvailability::Available,
            vec![wire],
            RowSelection::ExactOccurrence,
            ProvenanceMode::MarkersOnly,
        )
    }
}

fn occurrence_key(row: &Value) -> TestResult<&Value> {
    if row.pointer("/instanceId/state").and_then(Value::as_str) != Some("present") {
        return Err("a placement lacks its original occurrence identity".into());
    }
    row.pointer("/instanceId/value")
        .ok_or_else(|| "a placement lacks its occurrence key".into())
}

pub(super) fn matches_occurrence(row: &Value, expected: &[Value]) -> TestResult<bool> {
    let [selected] = expected else {
        return Err("an exact selection needs one SDK occurrence".into());
    };
    let key = occurrence_key(row)?;
    Occurrence::deserialize(key).map_err(|_| "invalid physical occurrence key")?;
    Ok(key == occurrence_key(selected)?)
}

fn require_coverage(coverage: &ContainerPlacementCoverage, expected_missing: usize) -> TestResult {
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

fn location(archive: &Archive, expected_missing: usize) -> TestResult<Table> {
    let key = Occurrence::configured("P4KX_LOCATION_OCCURRENCE")?;
    let snapshot = starmap::read_location_instances(
        archive,
        key.selection(),
        StarmapTraversalBudget::new(),
        None,
    )
    .map_err(|_| "read one exact location occurrence")?;
    require_marker_inventory(&snapshot.source_inventory)?;
    require_coverage(&snapshot.coverage, expected_missing)?;
    if snapshot.build.as_ref() != archive.build()
        || snapshot.root_entry_index != key.root_entry_index
    {
        return Err("location Build or selected root is unverified".into());
    }
    let [row] = snapshot.location_instances.as_slice() else {
        return Err("select exactly one positive location occurrence".into());
    };
    key.table(row)
}

fn grid(archive: &Archive, expected_missing: usize) -> TestResult<[Table; 2]> {
    let key = Occurrence::configured("P4KX_GRID_OCCURRENCE")?;
    let snapshot = starmap::read_container_placements(
        archive,
        key.selection(),
        StarmapTraversalBudget::new(),
        None,
    )
    .map_err(|_| "read one exact container occurrence")?;
    require_marker_inventory(&snapshot.source_inventory)?;
    require_coverage(&snapshot.coverage, expected_missing)?;
    if snapshot.build.as_ref() != archive.build()
        || snapshot.root_entry_index != key.root_entry_index
        || !snapshot.unresolved_container_links.is_empty()
        || !matches!(
            snapshot.location_physics_availability,
            DatasetAvailability::Available
        )
    {
        return Err("grid Build, selected root, links or availability is unverified".into());
    }
    let [instance] = snapshot.container_instances.as_slice() else {
        return Err("select exactly one physical container occurrence".into());
    };
    let [grid] = snapshot.location_physics_grids.as_slice() else {
        return Err("the occurrence must supply exactly one physical grid".into());
    };
    let container = instance
        .container
        .value()
        .ok_or("missing physical container")?;
    let wire = verify_grid_descriptor(archive, container, grid.as_ref())?;
    Ok([
        key.table(instance)?,
        Table::from_wire(
            snapshot.location_physics_availability,
            vec![wire],
            RowSelection::GridContainer(container.entry_index()),
            ProvenanceMode::MarkersOnly,
        )?,
    ])
}

fn verify_grid_descriptor(
    archive: &Archive,
    container: &starmap::PhysicalEntryRef,
    grid: &starmap::LocationPhysicsGrid,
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

fn claim<const N: usize>(tables: &[Table; N]) -> TestResult<String> {
    let mut evidence = OrderedPlacementEvidence::<N>::new()?;
    for (index, table) in tables.iter().enumerate() {
        for row in &table.rows {
            evidence.append(index, row)?;
        }
    }
    Ok(evidence.claim())
}

pub(crate) fn compare<const N: usize>(
    paths: [&str; N],
    read: impl FnOnce(&Archive) -> TestResult<OrderedPlacementEvidence<N>>,
    family: &str,
    label: &str,
) -> TestResult {
    let claim =
        with_bound_measurement_from_producer(&std::env::var(PRODUCER)?, |archive, measurement| {
            let evidence = read(archive)?;
            let claim = evidence.claim();
            let counts =
                evidence.verify(measurement, paths, [DatasetAvailability::Available; N])?;
            if counts.rows.contains(&0) || counts.source_uses == 0 || counts.physical_sources == 0 {
                return Err("missing placement rows or original source evidence".into());
            }
            for (path, count) in paths.into_iter().zip(counts.rows) {
                print_line(&format!("Complete {family} parity {path} rows={count}"));
            }
            print_line(&format!(
                "Complete {family} sourceUses={} physicalSources={}",
                counts.source_uses, counts.physical_sources
            ));
            Ok(claim)
        })?;
    print_line(&format!("{label}={claim}"));
    Ok(())
}

pub(crate) fn cold(
    read: impl FnOnce(&Archive) -> TestResult<String>,
    expected: &str,
    label: &str,
) -> TestResult {
    let expected = std::env::var(expected)?;
    with_archive(|archive| {
        if read(archive)? != expected {
            return Err(
                "cold placement sequence differs from the verified physical selection".into(),
            );
        }
        Ok(())
    })?;
    print_line(&format!("{label}={expected}"));
    Ok(())
}

#[test]
#[ignore = "installed Archive: configure the exact Build, location occurrence and verified claim"]
fn installed_location_occurrence_cold_query() -> TestResult {
    cold_location(0)
}

#[test]
#[ignore = "installed Archive: supply the independently counted missing targets for the selected root"]
fn installed_location_occurrence_cold_query_with_verified_absences() -> TestResult {
    cold_location(std::env::var("P4KX_LOCATION_VERIFIED_MISSING")?.parse()?)
}

fn cold_location(expected_missing: usize) -> TestResult {
    cold(
        |archive| claim(&[location(archive, expected_missing)?]),
        "P4KX_LOCATION_OCCURRENCE_EXPECTED",
        "locationOccurrenceObserved",
    )
}

#[test]
#[ignore = "installed Archive: configure the exact Build and one container occurrence with a grid"]
fn installed_grid_occurrence_cold_query() -> TestResult {
    cold_grid(0)
}

#[test]
#[ignore = "installed Archive: supply the independently counted missing targets for the selected root"]
fn installed_grid_occurrence_cold_query_with_verified_absences() -> TestResult {
    cold_grid(std::env::var("P4KX_GRID_VERIFIED_MISSING")?.parse()?)
}

fn cold_grid(expected_missing: usize) -> TestResult {
    cold(
        |archive| claim(&grid(archive, expected_missing)?),
        "P4KX_GRID_OCCURRENCE_EXPECTED",
        "gridOccurrenceObserved",
    )
}

#[test]
#[ignore = "same Build: select exact location and grid occurrences and a complete Full producer"]
fn installed_occurrence_placements_match_retained_complete_catalog() -> TestResult {
    compare_occurrences(0, 0)
}

#[test]
#[ignore = "same Build: supply the independently counted missing targets for each selected root"]
fn installed_occurrence_placements_match_retained_complete_catalog_with_verified_absences()
-> TestResult {
    compare_occurrences(
        std::env::var("P4KX_LOCATION_VERIFIED_MISSING")?.parse()?,
        std::env::var("P4KX_GRID_VERIFIED_MISSING")?.parse()?,
    )
}

fn compare_occurrences(location_missing: usize, grid_missing: usize) -> TestResult {
    let producer = std::env::var(PRODUCER)?;
    let (location_claim, grid_claim) =
        with_bound_measurement_from_producer(&producer, |archive, measurement| {
            let locations = [location(archive, location_missing)?];
            let grids = grid(archive, grid_missing)?;
            let claims = (claim(&locations)?, claim(&grids)?);
            let [location] = locations;
            let [container, grid] = grids;
            measurement.verify_placement_scope(
                [
                    "/placements/locationInstances",
                    "/placements/containerInstances",
                    "/placements/locationPhysicsGrids",
                ],
                &[location, container, grid],
            )?;
            Ok(claims)
        })?;
    print_line(&format!("locationOccurrenceExpected={location_claim}"));
    print_line(&format!("gridOccurrenceExpected={grid_claim}"));
    Ok(())
}
