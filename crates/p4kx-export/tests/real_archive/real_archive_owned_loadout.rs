// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;
use std::time::Instant;

use p4kx_export::catalog_queries::equipment::read_loadouts;
use p4kx_export::catalog_queries::{CatalogRecordSelection, DatasetAvailability};

use super::{CENSUS, Census, TestResult, equipment_input, print_line, require_marker_inventory};

#[test]
#[ignore = "installed Archive: configure the exact Build and independent Loadout census"]
fn installed_materialized_loadout_all_marker_timing() -> TestResult {
    let expected = Census::parse(&env::var(CENSUS)?)?;
    let started = Instant::now();
    equipment_input::with_archive(|archive| {
        let snapshot = read_loadouts(archive, CatalogRecordSelection::All, None)?;
        let elapsed = started.elapsed();
        require_marker_inventory(&snapshot.source_inventory)?;
        if snapshot.build.as_ref() != archive.build()
            || snapshot.rows.len() != expected.rows
            || !matches!(snapshot.availability, DatasetAvailability::Available)
        {
            return Err(
                "the materialized Loadout read differs from its nominated Build or rows".into(),
            );
        }
        print_line(&format!(
            "Materialized Loadout Marker timing: rows={} elapsedMillis={}",
            snapshot.rows.len(),
            elapsed.as_millis(),
        ));
        Ok(())
    })
}
