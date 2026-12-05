// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_extraction::{Archive, ProvenanceMode};

use super::expectation::{self, ExpectedLocations};
use super::{
    Occurrence, PRODUCER, RowSelection, Table, TestResult, claim, cold, complete, location_claim,
    print_line, with_bound_measurement_from_producer,
};

const ROUTE: &str = "P4KX_GRID_OCCURRENCE";

fn empty_location(archive: &Archive, key: &Occurrence) -> TestResult<String> {
    let snapshot = super::read_location(archive, key, 0)?;
    if !snapshot.location_instances.is_empty() {
        return Err("expected zero locations on the verified physical route".into());
    }
    location_claim::exact(archive.build(), key, &snapshot.coverage)
}

fn empty_locations(archive: &Archive) -> TestResult<(super::OrderedPlacementEvidence<2>, String)> {
    let expected = ExpectedLocations::configured_empty()?;
    let evidence = complete::read_locations(archive, &expected)?;
    let digest = location_claim::all(archive.build(), &expected, &evidence.claim())?;
    Ok((evidence, digest))
}

#[test]
#[ignore = "same Build: an available empty location table and positive grids"]
fn installed_empty_locations_match_complete_catalog() -> TestResult {
    let digest =
        with_bound_measurement_from_producer(&std::env::var(PRODUCER)?, |archive, measurement| {
            let (evidence, digest) = empty_locations(archive)?;
            let counts = evidence.verify(
                measurement,
                complete::LOCATIONS,
                [DatasetAvailability::Available; 2],
            )?;
            expectation::require_empty_and_witnesses(
                &counts.rows,
                counts.source_uses,
                counts.physical_sources,
            )?;
            print_line(&format!(
                "Empty location parity locations=0 grids={} sourceUses={} physicalSources={}",
                counts.rows[1], counts.source_uses, counts.physical_sources
            ));
            Ok(digest)
        })?;
    print_line(&format!("emptyLocationAllExpected={digest}"));
    Ok(())
}

#[test]
#[ignore = "isolated SDK visit: configure a verified zero-location and positive-grid claim"]
fn installed_empty_locations_cold_query() -> TestResult {
    cold(
        |archive| Ok(empty_locations(archive)?.1),
        "P4KX_EMPTY_LOCATION_ALL_EXPECTED",
        "emptyLocationAllObserved",
    )
}

#[test]
#[ignore = "same Build: one positive grid route and an available empty location table"]
fn installed_empty_location_and_positive_grid_match_complete_catalog() -> TestResult {
    let (route, grid_digest) = with_bound_measurement_from_producer(
        &std::env::var(PRODUCER)?,
        |archive, measurement| {
            let key = Occurrence::configured(ROUTE)?;
            let route = empty_location(archive, &key)?;
            let grids = super::read_grid(archive, &key, 0)?;
            let grid_digest = claim(&grids)?;
            let [container, descriptor] = grids;
            let empty = Table::from_wire(
                DatasetAvailability::Available,
                Vec::new(),
                RowSelection::All,
                ProvenanceMode::MarkersOnly,
            )?;
            let counts = measurement.verify_tables_with_retained_marker_origins(
                [
                    "/placements/locationInstances",
                    "/placements/containerInstances",
                    "/placements/locationPhysicsGrids",
                ],
                &[empty, container, descriptor],
            )?;
            expectation::require_empty_and_witnesses(
                &counts.rows,
                counts.source_uses,
                counts.physical_sources,
            )?;
            if counts.rows != [0, 1, 1] {
                return Err("the selected container and grid must each occur exactly once".into());
            }
            print_line(&format!(
                "Exact location parity locations=0 containers=1 grids=1 sourceUses={} physicalSources={}",
                counts.source_uses, counts.physical_sources
            ));
            Ok((route, grid_digest))
        },
    )?;
    print_line(&format!("emptyLocationOccurrenceExpected={route}"));
    print_line(&format!("gridOccurrenceExpected={grid_digest}"));
    Ok(())
}

#[test]
#[ignore = "isolated SDK visit: configure the verified physical route with zero typed locations"]
fn installed_empty_location_occurrence_cold_query() -> TestResult {
    cold(
        |archive| empty_location(archive, &Occurrence::configured(ROUTE)?),
        "P4KX_EMPTY_LOCATION_OCCURRENCE_EXPECTED",
        "emptyLocationOccurrenceObserved",
    )
}
