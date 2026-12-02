// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::equipment::{ShipBaseFacts, ShipSnapshot, ShipSourceSnapshot};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_export::{CatalogOptions, CatalogPublicationMode};
use p4kx_extraction::{Archive, DataForgeEntry, FieldOrigin};
use p4kx_testkit::{ArchiveBuilder, TestEntry, test_key};
use serde_json::json;

use super::super::super::{SHIP_BASE_FACTS, SHIPS};
use super::super::{Route, TestResult};
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

#[path = "../it/catalog_ship_cargo_fixture.rs"]
mod fixture;

const SHIP_RECORD: u32 = 3;

pub(super) fn read() -> TestResult<[Route; 2]> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("ship-cargo-fixture.p4k");
    let database = fixture::database(125, 975, false).build();
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(test_key()))?;
    let entry = DataForgeEntry::read(&archive)?;
    let mut options = CatalogOptions::new(UNIX_EPOCH);
    options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    let catalog = FixtureCatalogs::build(&archive, &entry, options)?;
    let selected = CatalogRecordSelection::RecordIndex(SHIP_RECORD);
    let languages = CatalogLanguageSelection::Selected(&[]);
    let session = CatalogQuerySession::from_entry(&archive, &entry, languages, None)?;
    let base =
        session.with_ship_sources(selected, None, |snapshot| compare(&snapshot, &catalog))??;
    let ships =
        session.with_ships(selected, None, |snapshot| compare_ship(&snapshot, &catalog))??;
    Ok([base, ships])
}

fn compare_ship(snapshot: &ShipSnapshot<'_>, catalog: &FixtureCatalogs) -> TestResult<Route> {
    let [source] = snapshot.rows() else {
        return Err("one exact physical Ship from the canonical SDK route".into());
    };
    let row = source
        .catalog_row()
        .ok_or("the serializable canonical Ship")?;
    let observed = serde_json::to_value(row)?;
    let expected = catalog
        .markers
        .pointer("/ships/0")
        .ok_or("the complete producer Ship")?;
    assert_eq!(
        &observed, expected,
        "the scoped SDK keeps the complete Ship wire value and markers"
    );
    let provenance = snapshot.provenance();
    assert_marker_inventory(provenance.inventory());
    assert!(
        provenance.variant_source_use_sets().is_empty(),
        "marker-only Ships keep zero detailed variant use sets"
    );
    catalog.assert_row_sources("/ships/0")?;
    Route::queried_value(
        SHIPS,
        row,
        "canonical Ship projection and synthetic producer parity witnessed; installed parity and peak memory open",
    )
}

fn compare(snapshot: &ShipSourceSnapshot<'_>, catalog: &FixtureCatalogs) -> TestResult<Route> {
    let [ship] = snapshot.rows() else {
        return Err("one exact Ship Record from the existing scoped SDK route".into());
    };
    assert!(
        ship.catalog_row().is_none(),
        "the source-only scope leaves variant and Catalog row evaluation to the canonical query"
    );
    let facts = ship.base_facts();
    let expected = catalog
        .markers
        .pointer(SHIP_BASE_FACTS)
        .ok_or("canonical Ship base facts table")?;
    let observed = json!({"availability": snapshot.availability(), "rows": [facts]});
    assert_eq!(
        &observed, expected,
        "the scoped typed row has the canonical wire values, order and encryption markers"
    );
    assert_marker_inventory(snapshot.source_inventory());
    verify_origins(facts, catalog)?;
    Route::queried_value(SHIP_BASE_FACTS, facts, None)
}

fn verify_origins(facts: &ShipBaseFacts, catalog: &FixtureCatalogs) -> TestResult<()> {
    let cargo = facts.cargo();
    let [left, right] = cargo.mounts() else {
        return Err("both exact reached CargoGrid occurrences".into());
    };
    assert_eq!(
        facts.ship_record_index().value(),
        Some(&SHIP_RECORD),
        "selected physical Ship"
    );
    assert_eq!(
        cargo.scu().value(),
        Some(&2.5),
        "both reached capacity operands contribute"
    );
    assert_eq!(
        left.attachment().target_record_index().value(),
        Some(&fixture::GRID_RECORD),
        "physical grid target"
    );
    for (field, origin) in [
        ("shipRecordIndex", facts.ship_record_index().origin()),
        ("cargo/scu", cargo.scu().origin()),
        ("cargo/mounts/0/position", left.position().origin()),
        ("cargo/mounts/0/capacityScu", left.capacity_scu().origin()),
        ("cargo/mounts/1/position", right.position().origin()),
        ("cargo/mounts/1/capacityScu", right.capacity_scu().origin()),
    ] {
        check_field(catalog, field, origin)?;
    }

    Ok(())
}

fn check_field(catalog: &FixtureCatalogs, field: &str, origin: &FieldOrigin) -> TestResult<()> {
    assert_eq!(
        origin.contains_encrypted_source(),
        Some(true),
        "encrypted physical Ship operand {field}"
    );
    assert!(
        origin.source_uses_refs().is_empty(),
        "marker-only Ship operand {field}"
    );
    let contributors = catalog.observed_uses(
        &format!("{SHIP_BASE_FACTS}/rows/0/{field}"),
        origin.source_set_complete(),
    )?;
    assert!(
        !contributors.is_empty(),
        "every scoped cargo operand retains independently resolvable source uses"
    );
    Ok(())
}
