// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};
use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::crafting::CrafterHostSnapshot;
use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use p4kx_export::{CatalogOptions, CatalogPublicationMode};
use p4kx_extraction::{Archive, DataForgeEntry, SourceValueState};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestInstance, TestLoadout,
    TestLoadoutEntry, TestStruct, TestValue, entity_schema, test_key,
};
use serde_json::json;

use super::{Route, TestResult};

#[path = "../support/crafter_mounts.rs"]
mod mounts;

pub(in super::super) const DATASET: &str = "/projections/crafterHosts";

const HOST: u32 = 0;
const MOUNTED: u32 = 1;
const OTHER_HOST: u32 = 3;
const EMPTY_SHIP: u32 = 4;
const BROKEN_SHIP: u32 = 5;
const EARLIER_HOST: u64 = 6;
const ALIAS_HOST: u64 = 7;
const ALIAS_GUID: u128 = 0x77;
const SHARED_SHIP_GUID: u128 = 0x100;
const COMPONENT: &str = "CrafterComponentParams";

pub(super) fn read() -> TestResult<Route> {
    let (_directory, archive) = open()?;
    let entry = DataForgeEntry::read(&archive)?;
    let catalog = catalogs(&archive, &entry)?;
    let table = catalog
        .markers
        .pointer(DATASET)
        .ok_or("the canonical crafter host table")?;
    let rows = table["rows"].as_array().ok_or("host rows")?;
    assert_eq!(
        rows.len(),
        4,
        "the Catalog retains all four physical ship hosts"
    );
    assert!(
        rows.iter()
            .any(|row| row.pointer("/shipRecordIndex/value") == Some(&json!(OTHER_HOST))),
        "another host exists outside the selected scope"
    );
    let (index, expected) = rows
        .iter()
        .enumerate()
        .find(|(_, row)| row.pointer("/shipRecordIndex/value") == Some(&json!(HOST)))
        .ok_or("the exact original host row")?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let snapshot = session.read_crafter_hosts(HOST, None)?;
    verify_mounts(&snapshot)?;
    assert_eq!(
        &serde_json::to_value(snapshot.availability)?,
        &table["availability"],
        "original availability"
    );
    assert_eq!(
        serde_json::to_value(&snapshot.rows)?,
        json!([expected]),
        "same selected physical host projection and markers"
    );
    for mount in 0..2 {
        catalog.assert_payload(&format!("{DATASET}/rows/{index}/mountPositions/{mount}"))?;
    }
    Route::queried_rows(
        DATASET,
        &snapshot.rows,
        "exact synthetic single-host producer parity available; installed producer parity open",
    )
}

fn catalogs(archive: &Archive, entry: &DataForgeEntry) -> TestResult<FixtureCatalogs> {
    let mut options = CatalogOptions::new(UNIX_EPOCH);
    options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    FixtureCatalogs::build(archive, entry, options)
}

#[test]
fn host_guids_are_sorted_and_deduplicated_after_the_physical_station_join() -> TestResult<()> {
    const FIRST: &str = "00000000-0000-0000-0000-0000000000ff";
    const SECOND: &str = "00000000-0000-0000-0000-000000000100";

    let (_directory, archive) = open()?;
    let entry = DataForgeEntry::read(&archive)?;
    let catalog = catalogs(&archive, &entry)?;
    for document in [&catalog.markers, &catalog.full] {
        let stations = document["definitions"]["crafters"]["rows"]
            .as_array()
            .ok_or("station rows")?;
        let [station, alias] = stations.as_slice() else {
            return Err("expected two physical stations".into());
        };
        let guid = station["guid"]["value"].as_str().ok_or("station GUID")?;
        assert_eq!(alias["guid"]["value"], guid, "stations share a GUID");
        let target = station["recordIndex"]["value"]
            .as_u64()
            .ok_or("station index")?;
        assert_eq!(target, u64::from(MOUNTED));
        let rows = document["projections"]["crafterHosts"]["rows"]
            .as_array()
            .ok_or("host rows")?;
        let mut physical = Vec::new();
        for row in rows {
            let mounted = row["crafter"]["targetRecordIndex"]["value"]
                .as_u64()
                .ok_or("mounted station index")?;
            if mounted == target {
                physical.push((
                    row["shipRecordIndex"]["value"]
                        .as_u64()
                        .ok_or("ship index")?,
                    row["shipGuid"]["value"].as_str().ok_or("ship GUID")?,
                ));
            }
        }
        assert_eq!(
            physical,
            [
                (u64::from(HOST), SECOND),
                (EARLIER_HOST, FIRST),
                (ALIAS_HOST, SECOND)
            ],
            "the other station's ship stays separate and both physical aliases survive"
        );
        let mut guids: Vec<_> = physical.iter().map(|(_, guid)| *guid).collect();
        guids.sort_unstable();
        guids.dedup();
        assert_eq!(
            guids,
            [FIRST, SECOND],
            "distinct hosts in canonical GUID order"
        );
    }
    Ok(())
}

#[test]
fn fleet_candidates_preserve_physical_mounts_and_empty_ships() -> TestResult<()> {
    use p4kx_export::catalog_queries::equipment::LoadoutOwnerSelection;
    use std::collections::{BTreeMap, BTreeSet};

    const OTHER_STATION: u32 = 2;
    let (_directory, archive) = open()?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let stations = BTreeSet::from([MOUNTED, OTHER_STATION]);
    let mut observed = BTreeMap::new();
    let selected = [HOST, OTHER_HOST, EMPTY_SHIP];
    let summary = parsed.visit_loadout_owners(
        LoadoutOwnerSelection::RecordIndices(&selected),
        None,
        |owner| -> TestResult<()> {
            let loadout = owner.row.as_ref().ok_or("missing fixture Loadout")?;
            observed.insert(
                owner.record_index,
                mounts::station_routes(loadout.ports(), &stations)?,
            );
            Ok(())
        },
    )?;
    assert_eq!(
        summary.owner_count,
        selected.len(),
        "every selected physical Ship is visited"
    );
    for index in selected {
        let snapshot = parsed.read_crafter_hosts(index, None)?;
        let mut expected = mounts::Mounts::new();
        for row in &snapshot.rows {
            let target = *row
                .crafter()
                .target_record_index()
                .value()
                .ok_or("missing physical crafter")?;
            for mount in row.mount_positions() {
                let position = mount.value().ok_or("missing physical route")?;
                expected
                    .entry(target)
                    .or_default()
                    .push(position.port_ordinals().to_vec());
            }
        }
        assert_eq!(
            observed.get(&index),
            Some(&expected),
            "the complete Loadout visit must reproduce each scoped ordered mount group"
        );
    }
    Ok(())
}

#[test]
fn single_host_empty_scope_and_missing_scope_are_distinct() -> TestResult<()> {
    let (_directory, archive) = open()?;
    let entry = DataForgeEntry::read(&archive)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let empty = session.read_crafter_hosts(EMPTY_SHIP, None)?;
    assert_eq!(
        empty.host_state,
        SourceValueState::Present,
        "the empty ship Loadout was resolved"
    );
    assert!(empty.rows.is_empty(), "no mount was authored");
    let not_ship = session.read_crafter_hosts(MOUNTED, None)?;
    assert_eq!(
        not_ship.host_state,
        SourceValueState::Absent,
        "the selected physical record is an Item"
    );
    assert!(
        not_ship.rows.is_empty(),
        "an Item does not admit a ship host"
    );
    let missing = session.read_crafter_hosts(u32::MAX, None)?;
    assert_eq!(
        missing.host_state,
        SourceValueState::Absent,
        "the selected Record does not exist"
    );
    assert!(missing.rows.is_empty(), "no unrelated ship is resolved");
    let broken = session.read_crafter_hosts(BROKEN_SHIP, None)?;
    assert_eq!(
        broken.host_state,
        SourceValueState::Unreadable,
        "an admitted but unresolvable ship is not absent"
    );
    assert!(
        broken.rows.is_empty(),
        "the malformed ship supplies no proved mounts"
    );
    Ok(())
}

fn verify_mounts(snapshot: &CrafterHostSnapshot) -> TestResult<()> {
    assert_marker_inventory(&snapshot.source_inventory);
    assert_eq!(
        snapshot.host_state,
        SourceValueState::Present,
        "the original ship has a resolved Loadout"
    );
    let [row] = snapshot.rows.as_slice() else {
        return Err("one physical host/crafter group".into());
    };
    assert_eq!(
        row.ship_record_index().value(),
        Some(&HOST),
        "scoped host identity"
    );
    assert_eq!(
        row.crafter().target_record_index().value(),
        Some(&MOUNTED),
        "the exact resolved station class selects only one GUID alias"
    );
    let [first, second] = row.mount_positions() else {
        return Err("two distinct authored mounts".into());
    };
    let first_path = first.value().ok_or("the first original port route")?;
    let second_path = second.value().ok_or("the second original port route")?;
    assert_eq!(
        first_path.loadout_record_index(),
        HOST,
        "the mount joins the exact Loadout root"
    );
    assert_ne!(
        first_path.port_ordinals(),
        second_path.port_ordinals(),
        "both repeated physical mounts survive"
    );
    assert_eq!(
        first_path.port_ordinals().len(),
        2,
        "the empty parent and its child are retained"
    );
    for mount in [first, second] {
        assert_eq!(
            mount.origin().contains_encrypted_source(),
            Some(true),
            "each mount retains its encrypted source"
        );
        assert!(
            mount.origin().source_uses_refs().is_empty(),
            "the SDK mount carries only its marker"
        );
    }
    Ok(())
}

fn open() -> TestResult<(tempfile::TempDir, Archive)> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("synthetic-crafter-hosts.p4k");
    let nested = TestLoadout::Manual(vec![TestLoadoutEntry::empty("rack").loadout(
        TestLoadout::Manual(vec![
            TestLoadoutEntry::class("first_slot", "mount_station"),
            TestLoadoutEntry::class("second_slot", "mount_station"),
        ]),
    )]);
    let single = |class| TestLoadout::Manual(vec![TestLoadoutEntry::class("slot", class)]);
    let database = entity_schema(DataForgeBuilder::new().version(8))
        .structure(TestStruct::new(COMPONENT).parent("DataForgeComponentParams"))
        .record(
            ship(SHARED_SHIP_GUID, "source_host")
                .loadout(nested)
                .record(),
        )
        .record(station("mount_station").record())
        .record(station("other_station").record())
        .record(
            ship(0x42, "other_host")
                .loadout(single("other_station"))
                .record(),
        )
        .record(ship(0x43, "empty_host").record())
        .record(
            ship(0x44, "broken_host")
                .record()
                .with_instance_index(u16::MAX),
        )
        .record(
            ship(0xff, "earlier_host")
                .loadout(single("mount_station"))
                .record(),
        )
        .record(
            ship(SHARED_SHIP_GUID, "alias_host")
                .loadout(single("mount_station"))
                .record(),
        );
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()).encrypted())
        .write_to(&path)?;
    Ok((directory, Archive::open_with_key(path, Some(test_key()))?))
}

fn ship(guid: u128, class: &str) -> TestEntity {
    TestEntity::new(
        guid,
        class,
        format!("libs/foundry/records/entities/spaceships/{class}.xml"),
    )
}

fn station(class: &str) -> TestEntity {
    TestEntity::new(
        ALIAS_GUID,
        class,
        format!("libs/foundry/records/entities/scitem/ships/{class}.xml"),
    )
    .component(TestValue::Struct(TestInstance::new(COMPONENT)))
}
