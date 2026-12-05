// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, BTreeSet};

use p4kx_export::catalog_queries::equipment::{LoadoutOwnerKind, LoadoutOwnerSelection};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, Checksum};
use sha2::{Digest as _, Sha256};

use super::mounts::{Mounts, station_routes};
use super::{HOSTS, STATIONS, verify_covered_mounts};
use crate::real_archive_catalog_table_parity::{
    Table, TestResult, require_marker_inventory, update_json_digest, wire_row,
    with_bound_measurement_from_producer,
};
use crate::real_archive_scoped_equipment_sdk::{component_family_parity, equipment_input};
use crate::real_archive_verification::print_line;

#[test]
#[ignore = "installed Archive: configure the exact Build"]
fn installed_crafter_fleet_cold_query() -> TestResult {
    equipment_input::with_archive(|archive| read_fleet(archive).map(|_| ()))
}

#[test]
#[ignore = "same Build: configure a complete Normal Full producer"]
fn installed_crafter_fleet_matches_retained_complete_catalog() -> TestResult {
    let producer = std::env::var("P4KX_CRAFTER_CATALOG_PRODUCER_REVISION")?;
    with_bound_measurement_from_producer(&producer, |archive, measurement| {
        let tables = read_fleet(archive)?;
        let report =
            measurement.verify_tables_with_retained_marker_origins([STATIONS, HOSTS], &tables)?;
        if report.rows.contains(&0) || report.source_uses == 0 || report.physical_sources == 0 {
            return Err("empty retained crafter fleet evidence".into());
        }
        print_line(&format!(
            "Retained crafter fleet rows={:?} sourceUses={} physicalSources={}",
            report.rows, report.source_uses, report.physical_sources
        ));
        Ok(())
    })
}

fn read_fleet(archive: &Archive) -> TestResult<[Table; 2]> {
    let session =
        CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let (stations, indices) = read_stations(archive, &parsed)?;
    let fleet = read_mounts(archive, &parsed, &indices)?;
    let mut rows = Vec::new();
    let mut routes = 0;
    for (index, host) in &fleet {
        let snapshot = parsed.read_crafter_hosts(*index, None)?;
        require_marker_inventory(&snapshot.source_inventory)?;
        let reported = if host.has_issues {
            std::slice::from_ref(index)
        } else {
            &[]
        };
        verify_covered_mounts(archive, *index, &snapshot, &host.mounts, reported)?;
        for row in &snapshot.rows {
            routes += row.mount_positions().len();
            rows.push(wire_row(row)?);
        }
    }
    if rows.is_empty() || routes == 0 {
        return Err("the installed fleet has no verified crafter mounts".into());
    }
    let mut hash = Sha256::new();
    update_json_digest(&mut hash, &(stations.rows(), &rows))?;
    let digest = Checksum::Sha256(hash.finalize().into()).hex();
    print_line(&format!(
        "Crafter SDK stations={} hosts={} groups={} routes={routes} markerSha256={digest}",
        indices.len(),
        fleet.len(),
        rows.len()
    ));
    Ok([
        stations,
        Table::complete_marker_rows(DatasetAvailability::Available, rows)?,
    ])
}

fn read_stations(
    archive: &Archive,
    parsed: &ParsedCatalogQueries<'_>,
) -> TestResult<(Table, BTreeSet<u32>)> {
    parsed.with_crafters(CatalogRecordSelection::All, None, |snapshot| {
        require_marker_inventory(&snapshot.source_inventory)?;
        component_family_parity::require_complete(
            STATIONS,
            snapshot.availability,
            snapshot.rows.len(),
            &snapshot.coverage,
        )?;
        if archive.build().is_none() || snapshot.build.as_ref() != archive.build() {
            return Err("station Build differs from the installed Archive".into());
        }
        let mut indices = BTreeSet::new();
        let mut rows = Vec::with_capacity(snapshot.rows.len());
        for station in &snapshot.rows {
            let index = *station
                .source()
                .record_index()
                .value()
                .ok_or("missing physical station Record")?;
            if !indices.insert(index) {
                return Err("duplicate physical station Record".into());
            }
            rows.push(wire_row(station)?);
        }
        Ok((
            Table::complete_marker_rows(snapshot.availability, rows)?,
            indices,
        ))
    })?
}

struct Host {
    mounts: Mounts,
    has_issues: bool,
}

fn read_mounts(
    archive: &Archive,
    parsed: &ParsedCatalogQueries<'_>,
    stations: &BTreeSet<u32>,
) -> TestResult<BTreeMap<u32, Host>> {
    let mut owners = BTreeSet::new();
    let mut issues = Vec::new();
    let mut fleet = BTreeMap::new();
    let summary =
        parsed.visit_loadout_owners(LoadoutOwnerSelection::Ships, None, |owner| -> TestResult {
            require_marker_inventory(&owner.source_inventory)?;
            let loadout = owner
                .row
                .as_ref()
                .ok_or("admitted Ship lacks a canonical Loadout")?;
            let index = owner.record_index;
            if !owners.insert(index)
                || !matches!(owner.entity_kind, LoadoutOwnerKind::Ship)
                || loadout.entity_kind() != owner.entity_kind
                || loadout.entity_guid() != owner.entity_guid
                || loadout.source_record_index().value() != Some(&index)
                || !owner.dependencies.is_complete()
            {
                return Err("incomplete or inconsistent physical Ship Loadout".into());
            }
            let has_issues = !loadout.issues().is_empty();
            if has_issues {
                issues.push(index);
            }
            let mounts = station_routes(loadout.ports(), stations)?;
            if !mounts.is_empty() {
                fleet.insert(index, Host { mounts, has_issues });
            }
            Ok(())
        })?;
    issues.sort_unstable();
    component_family_parity::require_reported_fields(
        "/loadouts",
        summary.availability,
        summary.row_count,
        &summary.coverage,
        &issues,
    )?;
    if summary.build.as_ref() != archive.build()
        || summary.owner_count != owners.len()
        || summary.row_count != owners.len()
        || !summary.dependencies_complete
        || !summary.missing_record_indices.is_empty()
    {
        return Err("the complete Ship Loadout sweep was not verified".into());
    }
    print_line(&format!(
        "Crafter fleet ships={} ownersWithReportedIssues={}",
        owners.len(),
        issues.len()
    ));
    Ok(fleet)
}
