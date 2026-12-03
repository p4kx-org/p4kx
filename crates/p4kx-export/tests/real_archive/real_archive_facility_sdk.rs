// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;

use p4kx_export::catalog_queries::equipment::{self, FacilitySnapshot};
use p4kx_export::catalog_queries::{
    CatalogRecordCoverage, CatalogRecordSelection, DatasetAvailability,
};
use p4kx_extraction::Archive;

use crate::real_archive_catalog_table_parity::{self as parity, Table, TestResult};
use crate::real_archive_resource_configurations_sdk as resources;
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification as report;

const TABLE: &str = "/configurations/facilities";
const PRODUCER: &str = "P4KX_FACILITY_CATALOG_PRODUCER_REVISION";

#[test]
#[ignore = "installed Archive: run separately with the nominated Build"]
fn installed_facilities_cold_query() -> TestResult {
    equipment_input::with_archive(|archive| {
        read(archive, |snapshot| {
            let owners = snapshot.rows();
            let rows: usize = owners.iter().map(|owner| owner.facilities.len()).sum();
            report::print_line(&format!(
                "Facility SDK cold: owners={} rows={rows} skippedLeftovers={} sourceUses=0 physicalSources=0",
                owners.len(),
                snapshot.coverage().skipped_leftovers,
            ));
            Ok(())
        })
    })
}

#[test]
#[ignore = "same Build: configure the completed Normal Full producer"]
fn installed_facilities_match_retained_complete_catalog() -> TestResult {
    let revision = env::var(PRODUCER)?;
    parity::with_bound_measurement_from_producer(&revision, |archive, measurement| {
        let table = read(archive, capture)?;
        let counts = measurement.verify_tables_with_retained_marker_origins([TABLE], &[table])?;
        if counts.source_uses == 0 || counts.physical_sources == 0 {
            return Err("the Full facility rows must resolve to original sources".into());
        }
        report::print_line(&format!(
            "Facility SDK parity: rows={} sourceUses={} physicalSources={}",
            counts.rows[0], counts.source_uses, counts.physical_sources,
        ));
        Ok(())
    })
}

fn read<T>(
    archive: &Archive,
    inspect: impl FnOnce(&FacilitySnapshot<'_>) -> TestResult<T>,
) -> TestResult<T> {
    equipment::with_facilities(archive, CatalogRecordSelection::All, None, |snapshot| {
        parity::require_marker_inventory(snapshot.source_inventory())?;
        if snapshot.build() != archive.build()
            || !matches!(snapshot.availability(), DatasetAvailability::Available)
            || snapshot.rows().is_empty()
        {
            return Err("expected facility owners on the nominated Build".into());
        }
        require_readable(snapshot.coverage())?;
        for owner in snapshot.rows() {
            if owner.facilities.is_empty() {
                return Err("a selected owner has no facility".into());
            }
            require_readable(&owner.dependency_coverage)?;
        }
        inspect(&snapshot)
    })?
}

fn require_readable(coverage: &CatalogRecordCoverage) -> TestResult {
    if !coverage.unreadable_headers.is_empty()
        || !coverage.unreadable_bodies.is_empty()
        || !coverage.incomplete_fields.is_empty()
    {
        return Err("the facility owner or its capacity dependency is incomplete".into());
    }
    Ok(())
}

fn capture(snapshot: &FacilitySnapshot<'_>) -> TestResult<Table> {
    let rows: Vec<_> = snapshot
        .rows()
        .iter()
        .flat_map(|owner| &owner.facilities)
        .collect();
    parity::capture_marker_rows(
        snapshot.availability(),
        &rows,
        snapshot.source_inventory(),
        resources::component_identity,
    )
}
