// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::ExportEntryCounts;
use p4kx_export::catalog_queries::shops::{
    ShopInventorySelection, ShopInventorySnapshot, read_shop_inventories_with_provenance_mode,
};
use p4kx_export::catalog_queries::{DatasetAvailability, ProvenanceMode};
use p4kx_extraction::Archive;
use serde_json::Value;

use super::with_archive;
use crate::real_archive_catalog_table_parity::{Origins, Table, TestResult, capture_rows};
use crate::real_archive_verification::print_line;

pub(super) const TABLE: &str = "/definitions/shopInventories";

#[test]
#[ignore = "real Archive: read all original Shop inventories in one isolated Full SDK process"]
fn installed_all_shop_inventories_cold_query() -> TestResult {
    with_archive(|archive| {
        let snapshot = read_all_inventories(archive)?;
        print_line(&format!(
            "complete Shop inventory SDK cold read: rows={}",
            snapshot.rows.len()
        ));
        Ok(())
    })
}

pub(super) fn capture(archive: &Archive, origins: &mut Origins) -> TestResult<Table> {
    let snapshot = read_all_inventories(archive)?;
    capture_rows(
        snapshot.availability,
        &snapshot.rows,
        &snapshot.source_inventory,
        origins,
        |row| {
            row.get("entryIndex")
                .and_then(Value::as_u64)
                .ok_or_else(|| "the Shop inventory row lacks a physical Entry index".into())
        },
    )
}

fn read_all_inventories(archive: &Archive) -> TestResult<ShopInventorySnapshot> {
    let snapshot = read_shop_inventories_with_provenance_mode(
        archive,
        ShopInventorySelection::All,
        ProvenanceMode::Full,
        None,
    )?;
    let coverage = &snapshot.coverage;
    let rows = snapshot.rows.len();
    let expected = ExportEntryCounts {
        selected: rows,
        read_successful: rows,
        projected: rows,
        ..ExportEntryCounts::default()
    };
    if archive.build().is_none()
        || snapshot.build.as_ref() != archive.build()
        || !matches!(snapshot.availability, DatasetAvailability::Available)
        || snapshot.source_inventory.provenance_mode() != ProvenanceMode::Full
        || rows == 0
        || !coverage.directory.source_set_complete()
        || coverage.entries != expected
        || !coverage.failures.is_empty()
    {
        return Err("expected complete physical Shop inventories from the exact Build".into());
    }
    Ok(snapshot)
}
