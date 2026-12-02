// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::equipment::LoadoutOwnerKind;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_export::{CatalogOptions, CatalogPublicationMode};
use p4kx_extraction::{Archive, DataForgeEntry};
use serde_json::Value;

use super::super::{ITEM_PORTS, LOADOUTS};
use super::{Route, TestResult};
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

#[path = "../it/loadouts_fixture/mod.rs"]
mod fixture;

const SHIP_RECORD: u32 = 0;

pub(super) fn read() -> TestResult<Route> {
    let directory = tempfile::tempdir()?;
    let archive = Archive::open_with_key(
        fixture::write_archive(directory.path())?,
        Some(p4kx_testkit::test_key()),
    )?;
    let entry = DataForgeEntry::read(&archive)?;
    let options = CatalogOptions {
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..CatalogOptions::new(UNIX_EPOCH)
    };
    let catalogs = FixtureCatalogs::build(&archive, &entry, options)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let selection = CatalogRecordSelection::RecordIndex(SHIP_RECORD);
    let parsed = session.parsed(None)?;
    let result = parsed.read_loadouts(selection, None)?;
    assert_marker_inventory(&result.source_inventory);
    let [row] = result.rows.as_slice() else {
        return Err("one selected original Loadout".into());
    };
    assert_eq!(row.record_index(), SHIP_RECORD, "physical Loadout owner");
    assert_eq!(row.entity_kind(), LoadoutOwnerKind::Ship, "original Ship");
    let port = row.port(&[0, 1]).ok_or("nested port occurrence")?;
    assert_eq!(
        port.name().value().map(String::as_str),
        Some("gun_2"),
        "the original nested port remains addressable"
    );
    let (position, expected) = canonical_loadout(&catalogs)?;

    assert_eq!(
        serde_json::to_value(row)?,
        *expected,
        "all selected nested ports and markers match the producer"
    );
    catalogs.assert_row_sources(&format!("{LOADOUTS}/{position}/ports/0/ports/1/name"))?;
    check_visitor(&parsed, selection, expected)?;
    check_ship_ports(&parsed, &catalogs)?;
    Route::queried_rows(
        LOADOUTS,
        &result.rows,
        "typed selected Loadout and synthetic producer parity witnessed; complete installed producer parity open",
    )
}

fn check_ship_ports(parsed: &ParsedCatalogQueries<'_>, catalogs: &FixtureCatalogs) -> TestResult {
    let rows = catalogs
        .markers
        .pointer(ITEM_PORTS)
        .and_then(|table| table["rows"].as_array())
        .ok_or("canonical declared ports")?;
    let (position, expected) = rows
        .iter()
        .enumerate()
        .find(|(_, row)| {
            row.pointer("/ownerRecordIndex/value")
                .and_then(Value::as_u64)
                == Some(u64::from(SHIP_RECORD))
        })
        .ok_or("the declared ship port container")?;
    parsed.with_item_ports(
        CatalogRecordSelection::RecordIndex(SHIP_RECORD),
        None,
        |snapshot| -> TestResult {
            assert_marker_inventory(&snapshot.source_inventory);
            let [container] = snapshot.rows.as_slice() else {
                return Err("one matching ship port container".into());
            };
            assert_eq!(
                serde_json::to_value(container)?,
                *expected,
                "the physical ship's declared port has canonical values and markers"
            );
            let path = "/ports/value/0/value/name";
            assert_eq!(
                expected
                    .pointer(&format!("{path}/value"))
                    .and_then(Value::as_str),
                Some("hardpoint_turret"),
                "the authored ship port keeps its physical name"
            );
            catalogs.assert_payload(&format!("{ITEM_PORTS}/rows/{position}{path}"))
        },
    )?
}

fn canonical_loadout(catalogs: &FixtureCatalogs) -> TestResult<(usize, &Value)> {
    catalogs
        .markers
        .pointer(LOADOUTS)
        .and_then(Value::as_array)
        .ok_or("canonical Loadouts")?
        .iter()
        .enumerate()
        .find(|(_, value)| {
            value
                .pointer("/sourceRecordIndex/value")
                .and_then(Value::as_u64)
                == Some(u64::from(SHIP_RECORD))
        })
        .ok_or_else(|| "physical Loadout row".into())
}

fn check_visitor(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
    expected: &Value,
) -> TestResult {
    let mut calls = Vec::new();
    let completed = parsed.visit_loadouts(selection, None, |owner| -> TestResult {
        assert_marker_inventory(&owner.source_inventory);
        let row = owner.row.as_ref().ok_or("selected visitor row")?;
        assert_eq!(
            serde_json::to_value(row)?,
            *expected,
            "the owner visitor preserves all nested values and markers"
        );
        calls.push(owner.record_index);
        Ok(())
    })?;
    assert_eq!(
        calls,
        [SHIP_RECORD],
        "the visitor keeps the selected physical owner"
    );
    assert_eq!(
        (completed.owner_count, completed.row_count),
        (1, 1),
        "one admitted and emitted owner"
    );
    Ok(())
}
