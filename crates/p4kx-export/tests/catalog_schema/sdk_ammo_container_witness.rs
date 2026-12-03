// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};
use p4kx_export::catalog_queries::equipment::WeaponSourceSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{Archive, DataForgeEntry, InputScope, SourceLocation};
use p4kx_testkit::{ArchiveBuilder, TestEntry};
use serde_json::{Value, json};

use super::super::super::AMMO_CONTAINERS;
use super::ammo_binding_witness;
use super::{Route, TestResult};

#[expect(
    dead_code,
    reason = "The parity witness uses the readable two-container fixture."
)]
#[path = "../it/catalog_ammo_containers_fixture.rs"]
mod fixture;

const OWNER: u32 = 2;
const CONTAINERS: &str = "/configurations/ammoContainers/rows";

pub(super) fn read() -> TestResult<Route> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("ammo-containers.p4k");
    let database = fixture::database(fixture::Case::Valid);
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let entry = DataForgeEntry::read(&archive)?;
    let catalog = ammo_binding_witness::normal(&archive, &entry)?;
    let mut route = None;
    let summary = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?
    .visit_weapon_sources(
        CatalogRecordSelection::All,
        None,
        |index, snapshot| -> TestResult<()> {
            assert_eq!(
                index, OWNER,
                "the visitor keeps the physical container owner"
            );
            route = Some(verify(&snapshot, &catalog)?);
            Ok(())
        },
    )?;
    assert_eq!(
        summary.owner_count(),
        1,
        "the fixture admits exactly one container owner"
    );
    route.ok_or_else(|| "expected the canonical ammo container owner".into())
}

fn verify(snapshot: &WeaponSourceSnapshot<'_>, catalog: &FixtureCatalogs) -> TestResult<Route> {
    let [owner] = snapshot.rows() else {
        return Err("the exact container-only fixture Item".into());
    };
    let [first, second] = owner.ammo_containers.as_slice() else {
        return Err("both physical container slots from the same Item".into());
    };
    assert!(
        owner.weapon_actions.is_empty(),
        "the Item authors only containers"
    );
    assert!(
        snapshot.coverage().unreadable_bodies.is_empty()
            && snapshot.coverage().incomplete_fields.is_empty(),
        "both admitted component bodies and field scopes are readable"
    );
    for (row, ordinal, capacity) in [(first, 1, -7), (second, 2, 0)] {
        assert_eq!(
            row.owner().record_index().value(),
            Some(&OWNER),
            "physical Item"
        );
        assert_eq!(
            row.owner().component_ordinal().value(),
            Some(&ordinal),
            "original array slot, including the preceding non-container component"
        );
        assert_eq!(
            row.max_ammo_count().value(),
            Some(&capacity),
            "the typed quantity preserves the authored signed count"
        );
    }
    let rows = serde_json::to_value(&owner.ammo_containers)?;
    assert_eq!(
        Some(&rows),
        catalog.markers.pointer(CONTAINERS),
        "the scoped query preserves the Normal Catalog's ordered rows and their markers"
    );
    let [first, second] = rows.as_array().ok_or("the SDK row array")?.as_slice() else {
        return Err("the two serialized SDK rows".into());
    };
    assert_marker_inventory(snapshot.source_inventory());
    for ordinal in 0..2 {
        catalog.assert_row_sources(&format!("{CONTAINERS}/{ordinal}"))?;
    }
    verify_attachment_sources(first, second, catalog)?;
    Route::queried_rows(AMMO_CONTAINERS, &owner.ammo_containers, None)
}

fn verify_attachment_sources(
    first: &Value,
    second: &Value,
    catalog: &FixtureCatalogs,
) -> TestResult<()> {
    assert_eq!(
        first.pointer("/attachableEntities/value"),
        Some(&json!([])),
        "the first slot retains its authored empty attachable array"
    );
    assert_eq!(
        second.pointer("/hideAttachments/value"),
        Some(&json!([])),
        "the second slot retains its authored empty hide array"
    );
    let [before, after] = array(first, "/hideAttachments/value")? else {
        return Err("the two ordered hide-attachment entries".into());
    };
    let threshold = |slot: usize, row: &Value, expected| {
        let path = "/value/ammoThreshold";
        let cell = row.pointer(path).ok_or("the authored hide threshold")?;
        check_source(
            catalog,
            &format!("{CONTAINERS}/0/hideAttachments/value/{slot}{path}"),
            cell,
            &json!(expected),
        )
    };
    assert!(
        threshold(0, before, 7)? < threshold(1, after, 0)?,
        "the two hide thresholds retain distinct original value occurrences in source order"
    );
    let [attachment] = array(second, "/attachableEntities/value")? else {
        return Err("the sole authored attachable entity".into());
    };
    let port = attachment
        .pointer("/value/targetPort")
        .ok_or("the original attachable target port")?;
    check_source(
        catalog,
        &format!("{CONTAINERS}/1/attachableEntities/value/0/value/targetPort"),
        port,
        &json!({"type":"gameText","sourceText":"fixture-target"}),
    )?;
    Ok(())
}

fn array<'row>(row: &'row Value, pointer: &str) -> TestResult<&'row [Value]> {
    row.pointer(pointer)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| format!("expected the ordered array at {pointer}").into())
}

fn check_source(
    catalog: &FixtureCatalogs,
    path: &str,
    cell: &Value,
    value: &Value,
) -> TestResult<u64> {
    assert_eq!(cell["value"], *value, "the original field value at {path}");
    assert_eq!(
        cell["state"], "present",
        "the authored field is present at {path}"
    );
    assert_eq!(
        cell["containsEncryptedSource"], true,
        "the field retains the original encryption at {path}"
    );
    catalog
        .contributors(path)?
        .iter()
        .find_map(|used| {
            let SourceLocation::Subresource {
                namespace,
                indices,
                field,
            } = used.location()
            else {
                return None;
            };
            let [record, ordinal] = indices.as_slice() else {
                return None;
            };
            (namespace == "dataforgeValue"
                && *record == u64::from(OWNER)
                && field == "$value"
                && used.scope() == InputScope::Payload)
                .then_some(*ordinal)
        })
        .ok_or_else(|| format!("no original physical Item value at {path}").into())
}

#[test]
fn marked_ammo_container_slots_keep_ordered_original_occurrences() -> TestResult<()> {
    read()?;
    Ok(())
}
