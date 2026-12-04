// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::{collections::HashSet, env};

use p4kx_export::catalog_queries::equipment::{
    FacilityInstance, FacilityInteriorCoverageSnapshot, FacilityInteriorPlacementSnapshot,
    FacilityInteriorPlacementVisitSummary, FacilityKind,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, DatasetAvailability,
};
use p4kx_extraction::{Archive, Build, DataForgeEntry, SourceValueState};
use serde_json::Value;

use crate::real_archive_catalog_table_parity::{
    StreamedInteriorDigests, Table, TestResult, require_marker_inventory, wire_row,
    with_bound_measurement_from_producer,
};
use crate::real_archive_scoped_equipment_sdk::equipment_input::with_archive;
use crate::real_archive_verification::print_line;

const DATASET: &str = "/placements/facilityInteriorCoverage";
const PRODUCER: &str = "P4KX_FACILITY_INTERIOR_CATALOG_PRODUCER_REVISION";
const SHIP: &str = "P4KX_FACILITY_INTERIOR_SDK_RECORD";

#[test]
#[ignore = "same Build: configure the installed Archive and exact completed Normal producer"]
fn installed_all_facility_interior_placements_match_retained_complete_catalog() -> TestResult {
    let revision = env::var(PRODUCER)?;
    with_bound_measurement_from_producer(&revision, |archive, measurement| {
        let mut evidence = StreamedInteriorDigests::default();
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let summary = visit_installed(&session, nominated_build(archive)?, |owner| {
            evidence.retain(owner)
        })?;
        let counts = evidence.compare(measurement)?;
        if counts.rows != [summary.coverage_count, summary.placement_count] {
            return Err("retained Interior row counts differ from the completed visitor".into());
        }
        print_line(&format!(
            "complete Facility Interior SDK parity: sourceUses={} physicalSources={}",
            counts.source_uses, counts.physical_sources,
        ));
        Ok(())
    })
}

#[test]
#[ignore = "standalone cold Interior placement visit: configure the exact installed Build"]
fn installed_all_facility_interior_placements_cold_visit() -> TestResult {
    with_archive(|archive| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let summary = visit_installed(&session, nominated_build(archive)?, |_| Ok(()))?;
        if summary.owner_count == 0 {
            return Err("the installed Interior visit emitted no physical Ship owners".into());
        }
        Ok(())
    })
}

fn visit_installed(
    session: &CatalogQuerySession<'_>,
    build: &Build,
    mut inspect: impl FnMut(&FacilityInteriorPlacementSnapshot) -> TestResult,
) -> TestResult<FacilityInteriorPlacementVisitSummary> {
    let mut seen = HashSet::new();
    let mut incomplete = 0;
    let summary =
        session
            .parsed(None)?
            .visit_facility_interior_placements(None, |owner| -> TestResult {
                let coverage = &owner.coverage;
                require_marker_inventory(&coverage.source_inventory)?;
                if coverage.build.as_ref() != Some(build)
                    || coverage.root_state != SourceValueState::Present
                    || !seen.insert(coverage.ship_record_index)
                {
                    return Err("the installed visit did not emit a distinct physical Ship".into());
                }
                incomplete += usize::from(!coverage.complete);
                inspect(owner)
            })?;
    if summary.build.as_ref() != Some(build)
        || !matches!(summary.availability, DatasetAvailability::Available)
        || summary.owner_count != seen.len()
        || summary.incomplete_owner_count != incomplete
        || summary.placement_count == 0
        || summary.coverage_count == 0
    {
        return Err("the installed Build has no verified nonempty Interior placement visit".into());
    }
    print_line(&format!(
        "Facility Interior SDK visit: ships={} coverage={} placements={} incompleteShips={incomplete}",
        summary.owner_count, summary.coverage_count, summary.placement_count,
    ));
    Ok(summary)
}

#[test]
#[ignore = "configure a verified Build and semicolon-separated physical Ship Record paths"]
fn installed_ship_facility_sources_match_separate_queries() -> TestResult {
    let paths = env::var("P4KX_SHIP_FACILITY_RECORD_PATHS")?;
    with_archive(|archive| {
        let entry = DataForgeEntry::read(archive)?;
        let mut indices = Vec::new();
        {
            let forge = entry.open()?;
            for path in paths.split(';') {
                let mut matches = forge.records_at_path(path);
                let ship = matches.next().ok_or("missing selected Ship")?;
                if matches.next().is_some() {
                    return Err("ambiguous selected Ship".into());
                }
                indices.push(ship.index());
            }
        }
        let session = CatalogQuerySession::from_entry(
            archive,
            &entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?;
        let parsed = session.parsed(None)?;
        for (ordinal, index) in indices.into_iter().enumerate() {
            let combined = parsed.read_ship_facility_placements(index, None)?;
            require_marker_inventory(&combined.coverage.source_inventory)?;
            let mut separate = parsed.read_loadout_facility_placements(index, None)?.rows;
            separate.extend(parsed.read_facility_interior_placements(index, None)?.rows);
            if combined.coverage.root_state != SourceValueState::Present
                || serde_json::to_vec(&combined.rows)? != serde_json::to_vec(&separate)?
            {
                return Err("selected ship or combined placement markers differ".into());
            }
            let count = |kind, room| {
                combined
                    .rows
                    .iter()
                    .filter(|row| {
                        row.interior_placement().is_some() == room
                            && row.facilities().any(|(family, _)| family == kind)
                    })
                    .count()
            };
            print_line(&format!(
                "selection={ordinal} complete={} rooms={} mountedCrafters={} roomCrafters={} roomPanels={} roomTransportPanels={}",
                combined.is_complete(),
                combined.coverage.rows.len(),
                count(FacilityKind::Crafter, false),
                count(FacilityKind::Crafter, true),
                count(FacilityKind::ControlPanel, true),
                count(FacilityKind::TransportGatewayControlPanel, true),
            ));
        }
        Ok(())
    })
}

#[test]
#[ignore = "standalone nomination: configure the installed Build and private exact Record path"]
fn installed_facility_interior_nominate_record() -> TestResult {
    let path = env::var("P4KX_FACILITY_INTERIOR_SDK_RECORD_PATH")?;
    with_archive(|archive| {
        let input = DataForgeEntry::read(archive)?;
        let forge = input.open()?;
        let mut records = forge.records_at_path(&path);
        let record = records
            .next()
            .ok_or("the requested Record path is absent")?;
        if records.next().is_some() {
            return Err("the requested Record path has multiple physical occurrences".into());
        }
        print_line(&format!(
            "Facility Interior SDK Record index: {}",
            record.index()
        ));
        Ok(())
    })
}

#[test]
#[ignore = "same Build: configure the installed Archive, completed Normal Catalog and physical Ship"]
fn installed_facility_interior_matches_retained_complete_catalog() -> TestResult {
    let revision = env::var(PRODUCER)?;
    let ship: u32 = env::var(SHIP)?.parse()?;
    with_bound_measurement_from_producer(&revision, |archive, measurement| {
        let rows = selected_rooms(archive, ship)?;
        let counts = measurement.verify_interior_ship_rows(DATASET, ship, &rows, None)?;
        report(
            "retained-parity",
            &rows,
            (counts.source_uses, counts.physical_sources),
        );
        Ok(())
    })
}

#[test]
#[ignore = "same Build: configure the installed Archive, completed Normal Catalog and physical Ship"]
fn installed_facility_interior_placements_match_retained_complete_catalog() -> TestResult {
    let revision = env::var(PRODUCER)?;
    let ship: u32 = env::var(SHIP)?.parse()?;
    with_bound_measurement_from_producer(&revision, |archive, measurement| {
        let selected = selected_placements(archive, ship)?;
        let counts = measurement.verify_interior_ship_rows(
            DATASET,
            ship,
            &selected.coverage,
            Some(&selected.placements),
        )?;
        selected.report(
            "retained-placements",
            (counts.source_uses, counts.physical_sources),
        );
        Ok(())
    })
}

#[test]
#[ignore = "standalone cold placement query: configure the installed Build and physical Ship"]
fn installed_facility_interior_placements_cold_query() -> TestResult {
    let ship: u32 = env::var(SHIP)?.parse()?;
    with_archive(|archive| {
        selected_placements(archive, ship)?.report("cold-placements", (0, 0));
        Ok(())
    })
}

#[test]
#[ignore = "standalone cold query: configure the installed Build and physical Ship"]
fn installed_facility_interior_cold_query() -> TestResult {
    let ship: u32 = env::var(SHIP)?.parse()?;
    with_archive(|archive| {
        let rows = selected_rooms(archive, ship)?;
        report("cold-query", &rows, (0, 0));
        Ok(())
    })
}

fn selected_rooms(archive: &Archive, ship: u32) -> TestResult<Vec<Value>> {
    let build = nominated_build(archive)?;
    let session =
        CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let snapshot = session
        .parsed(None)?
        .read_facility_interior_coverage(ship, None)?;
    checked_rooms(build, ship, &snapshot)
}

struct SelectedInterior {
    coverage: Vec<Value>,
    placements: Table,
}

impl SelectedInterior {
    fn report(&self, lane: &str, (uses, sources): (usize, usize)) {
        print_line(&format!(
            "Facility Interior SDK {lane}: coverage={} placements={} sourceUses={uses} physicalSources={sources}",
            self.coverage.len(),
            self.placements.rows().len(),
        ));
    }
}

fn selected_placements(archive: &Archive, ship: u32) -> TestResult<SelectedInterior> {
    let build = nominated_build(archive)?;
    let session =
        CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let snapshot = session
        .parsed(None)?
        .read_facility_interior_placements(ship, None)?;
    let coverage = checked_rooms(build, ship, &snapshot.coverage)?;
    let rows = physical_placements(ship, &snapshot.rows)?;
    let placements = Table::interior_marker_placements(snapshot.availability, ship, rows)?;
    Ok(SelectedInterior {
        coverage,
        placements,
    })
}

fn nominated_build(archive: &Archive) -> TestResult<&Build> {
    let build = archive
        .build()
        .ok_or("the installed Archive lacks a Build")?;
    if build.change_number() != env::var("P4KX_NEW_SDK_BUILD")? {
        return Err("the installed Archive differs from the nominated Build".into());
    }
    Ok(build)
}

fn checked_rooms(
    build: &Build,
    ship: u32,
    snapshot: &FacilityInteriorCoverageSnapshot,
) -> TestResult<Vec<Value>> {
    require_marker_inventory(&snapshot.source_inventory)?;
    if snapshot.build.as_ref() != Some(build)
        || snapshot.ship_record_index != ship
        || snapshot.root_state != SourceValueState::Present
        || !snapshot.complete
    {
        return Err(
            "the nominated Ship has no complete SDK room scope on the matching Build".into(),
        );
    }
    let rows = snapshot
        .rows
        .iter()
        .map(wire_row)
        .collect::<TestResult<Vec<_>>>()?;
    if !rows.iter().any(|row| {
        row.pointer("/containers/0/container/state")
            .and_then(Value::as_str)
            == Some("present")
    }) {
        return Err("the selected Ship must open at least one original room".into());
    }
    Ok(rows)
}

fn physical_placements(ship: u32, rows: &[FacilityInstance]) -> TestResult<Vec<Value>> {
    if rows.is_empty() {
        return Err(
            "the selected Ship must contain an original Interior facility placement".into(),
        );
    }
    if !rows.iter().all(|row| {
        row.ship_record_index().value() == Some(&ship)
            && row.interior_placement().is_some()
            && row.configurations().next().is_some()
    }) {
        return Err(
            "every SDK placement must belong to the nominated Ship and retain a configuration"
                .into(),
        );
    }
    rows.iter().map(wire_row).collect()
}

fn report(lane: &str, rows: &[Value], (uses, sources): (usize, usize)) {
    print_line(&format!(
        "Facility Interior SDK {lane}: rows={} sourceUses={uses} physicalSources={sources}",
        rows.len()
    ));
}
