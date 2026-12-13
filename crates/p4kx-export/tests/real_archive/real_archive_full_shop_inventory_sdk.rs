// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::ExportEntryCounts;
use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_export::catalog_queries::shops::{
    ShopInventorySelection, ShopInventorySnapshot, read_shop_inventories,
};
use p4kx_extraction::Archive;
use serde_json::Value;

use super::with_archive;
use crate::real_archive_catalog_table_parity::{
    Origins, Table, TestResult, capture_rows, require_marker_inventory,
};
use crate::real_archive_marker_sequence::EntryClaim;
use crate::real_archive_verification::print_line;

#[path = "real_archive_shop_inventory_path.rs"]
mod by_path;

pub(super) const TABLE: &str = "/definitions/shopInventories";

#[test]
#[ignore = "real Archive: read all original Shop inventories in one isolated SDK process"]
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

pub(super) struct InventoryComparison {
    pub(super) table: Table,
    pub(super) entries: EntryClaim,
    path: by_path::PathClaim,
}

impl InventoryComparison {
    pub(super) fn report_path(&self) -> TestResult {
        let claim = serde_json::to_string(&self.path)?;
        print_line(&format!("shopPathExpected={claim}"));
        Ok(())
    }
}

pub(super) fn capture(archive: &Archive, origins: &mut Origins) -> TestResult<InventoryComparison> {
    let snapshot = read_all_inventories(archive)?;
    let table = capture_rows(
        snapshot.availability,
        &snapshot.rows,
        &snapshot.source_inventory,
        origins,
        |row| {
            row.get("entryIndex")
                .and_then(Value::as_u64)
                .ok_or_else(|| "the Shop inventory row lacks a physical Entry index".into())
        },
    )?;
    Ok(InventoryComparison {
        table,
        entries: claim(&snapshot)?,
        path: by_path::compare(archive, &snapshot.rows)?,
    })
}

pub(super) fn cold_claim(archive: &Archive) -> TestResult<EntryClaim> {
    claim(&read_all_inventories(archive)?)
}

fn claim(snapshot: &ShopInventorySnapshot) -> TestResult<EntryClaim> {
    EntryClaim::for_rows(
        TABLE,
        snapshot.build.as_ref(),
        snapshot.availability,
        snapshot.coverage.entries,
        &snapshot.rows,
    )
}

fn read_all_inventories(archive: &Archive) -> TestResult<ShopInventorySnapshot> {
    let snapshot = read_inventories(archive, ShopInventorySelection::All)?;
    if snapshot.rows.is_empty() {
        return Err("expected physical Shop inventories".into());
    }
    Ok(snapshot)
}

fn read_inventories(
    archive: &Archive,
    selection: ShopInventorySelection<'_>,
) -> TestResult<ShopInventorySnapshot> {
    let snapshot = read_shop_inventories(archive, selection, None)?;
    require_marker_inventory(&snapshot.source_inventory)?;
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
        || !matches!(
            (rows, snapshot.availability),
            (0, DatasetAvailability::Absent) | (1.., DatasetAvailability::Available)
        )
        || !coverage.directory.source_set_complete()
        || coverage.entries != expected
        || !coverage.failures.is_empty()
    {
        return Err("expected complete physical Shop inventories from the exact Build".into());
    }
    Ok(snapshot)
}

#[test]
fn inventory_claim_covers_duplicate_paths_and_encryption() -> TestResult {
    use p4kx_testkit::{ArchiveBuilder, TestEntry, write_build_manifest};

    let directory = tempfile::tempdir()?;
    write_build_manifest(directory.path(), "fixture", "1.2.3", "456", "shops")?;
    let path = directory.path().join("Data.p4k");
    let source = r#"{"Inventory":[]}"#;
    ArchiveBuilder::new()
        .entry(TestEntry::stored(
            r"Data\Scripts\ShopInventories\Inv_Sample.json",
            source,
        ))
        .entry(
            TestEntry::stored("data/scripts/shopinventories/inv_sample.JSON", source).encrypted(),
        )
        .write_to(&path)?;
    let archive = Archive::open_with_key(&path, Some(p4kx_testkit::test_key()))?;
    let snapshot = read_all_inventories(&archive)?;
    assert_eq!(snapshot.rows.len(), 2, "both physical Entries contribute");
    by_path::check_fixture(&archive, &snapshot.rows)?;
    let expected = claim(&snapshot)?;
    assert_eq!(
        cold_claim(&archive)?,
        expected,
        "the cold read retains the same ordered rows"
    );
    let locked = Archive::open(&path)?;
    assert!(
        by_path::compare(&locked, &snapshot.rows).is_err(),
        "an unreadable path member cannot certify the ordered selection"
    );
    assert!(
        cold_claim(&locked).is_err(),
        "an unreadable encrypted Entry prevents verification"
    );
    Ok(())
}
