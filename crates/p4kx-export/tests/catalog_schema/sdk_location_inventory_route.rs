// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::CatalogOptions;
use p4kx_export::catalog_queries::CatalogRecordSelection;
use p4kx_export::catalog_queries::starmap::with_location_inventories_from;
use p4kx_extraction::{Archive, DataForgeEntry, Filter};
use p4kx_testkit::{ArchiveBuilder, TestEntry, TestValue};

use super::component_parity::marker_rows;
use super::{Route, TestResult};
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

#[path = "../it/location_inventories/database.rs"]
mod data;

const DATASET: &str = "/placements/locationInventories";

pub(super) fn read() -> TestResult<Route> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    let empty = data::owner(1)
        .value("containerParams", TestValue::Reference(data::CONTAINER))
        .value("locations", TestValue::Array(Vec::new()))
        .value("locationRedirects", TestValue::Array(Vec::new()));
    let database = data::database(&[20, 10, 20], &[(20, 10)]).record(empty);
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .write_to(&path)?;
    let archive = Archive::open(&path)?;
    let entry = DataForgeEntry::read(&archive)?;
    let filter = Filter::new("local");
    let mut options = CatalogOptions::new(UNIX_EPOCH);
    options.filter = Some(&filter);
    let catalog = FixtureCatalogs::build(&archive, &entry, options)?;
    with_location_inventories_from(
        &archive,
        &entry,
        CatalogRecordSelection::All,
        None,
        |snapshot| {
            assert_marker_inventory(snapshot.source_inventory());
            assert_eq!(
                snapshot.rows().len(),
                2,
                "both physical inventory declarations"
            );
            marker_rows(DATASET, snapshot.availability(), snapshot.rows(), &catalog)?;
            Route::queried_rows(DATASET, snapshot.rows(), None)
        },
    )?
}

#[test]
fn standard_and_selective_inventories_share_slots_and_order() -> TestResult {
    read()?;
    Ok(())
}
