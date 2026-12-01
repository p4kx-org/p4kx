// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::flares::{self, FlareLibrarySelection, FlareLibrarySnapshot};
use p4kx_export::catalog_queries::{DatasetAvailability, ProvenanceMode};
use p4kx_extraction::Archive;
use serde_json::Value;

use crate::real_archive_catalog_table_parity::{self, Origins, Table, TestResult};
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification::print_line;

pub(crate) const TABLE: &str = "/definitions/flareLibraries";

pub(crate) fn read_complete_table(archive: &Archive, origins: &mut Origins) -> TestResult<Table> {
    let snapshot = read_complete(archive)?;
    real_archive_catalog_table_parity::capture_rows(
        snapshot.availability,
        &snapshot.rows,
        &snapshot.source_inventory,
        origins,
        |row| {
            row.pointer("/identity/entryIndex")
                .and_then(Value::as_u64)
                .ok_or_else(|| "required physical flare library Entry index".into())
        },
    )
}

#[test]
#[ignore = "standalone cold query: configure the installed Archive and expected Build"]
fn installed_flare_libraries_cold_query() -> TestResult {
    equipment_input::with_archive(|archive| {
        let snapshot = read_complete(archive)?;
        print_line(&format!(
            "Flare Library SDK cold query: rows={} selected={} skipped={} sourceUses={} physicalSources={}",
            snapshot.rows.len(),
            snapshot.entries.selected,
            snapshot.entries.intentionally_skipped,
            snapshot.source_inventory.iter_uses().len(),
            snapshot.source_inventory.iter_sources().len(),
        ));
        Ok(())
    })
}

fn read_complete(archive: &Archive) -> TestResult<FlareLibrarySnapshot> {
    let snapshot = flares::read_flare_libraries_with_provenance_mode(
        archive,
        FlareLibrarySelection::All,
        ProvenanceMode::Full,
        None,
    )?;
    let rows = snapshot.rows.len();
    let entries = snapshot.entries;
    if snapshot.build.as_ref() != archive.build()
        || !matches!(snapshot.availability, DatasetAvailability::Available)
        || !snapshot.directory.source_set_complete()
        || rows == 0
        || entries.read_successful != entries.selected
        || entries.projected != rows
        || entries.selected.checked_sub(entries.intentionally_skipped) != Some(rows)
        || entries.failed_required_reads != 0
        || entries.failed_projections != 0
        || entries.failed_dependencies != 0
        || entries.failed_selection_candidates != 0
    {
        return Err("the Flare SDK must account for every selected physical library Entry".into());
    }
    Ok(snapshot)
}
