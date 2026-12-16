// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestLoadout, TestLoadoutEntry,
    TestPort,
};
use serde_json::json;

use super::super::ReducedError;
use super::{STANDARD, TestResult};

fn grid_database() -> Vec<u8> {
    let rack = TestEntity::new(
        0x1063_0405,
        "FixtureStorageRack",
        "libs/foundry/records/entities/scitem/fixture/rack.xml",
    )
    .port(TestPort::new("storage").sizes(1, 3))
    .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::reference(
        "storage", STANDARD,
    )]));
    let rover = TestEntity::new(
        0x1063_0407,
        "FixtureRover",
        "libs/foundry/records/entities/groundvehicles/fixture/rover.xml",
    )
    .vehicle("", "");
    let empty = TestEntity::new(
        0x1063_0406,
        "FixtureEmptyRack",
        "libs/foundry/records/entities/scitem/fixture/empty_rack.xml",
    )
    .loadout(TestLoadout::Manual(Vec::new()));
    p4kx_testkit::cargo_grid_facility_database()
        .record(rover.record())
        .record(rack.record())
        .record(empty.record())
        .build()
}

#[test]
fn standalone_item_keeps_its_default_grid_without_adding_a_vehicle_placement() -> TestResult {
    let database = grid_database();
    let scratch = tempfile::tempdir()?;
    let staged = super::stage(scratch.path(), database)?;
    let rows = serde_json::to_value(&staged.loadouts)?;
    let [ship, item, vehicle] = rows.as_array().ok_or("reduced Loadouts")?.as_slice() else {
        return Err("only the ship, populated Item and ground vehicle emit rows".into());
    };
    assert_eq!(ship["entityKind"]["value"], "ship");
    assert_eq!(item["entityKind"]["value"], "item");
    assert_eq!(vehicle["entityKind"]["value"], "ship");
    assert_eq!(item["sourceRecordIndex"]["value"], 5, "physical Item index");
    assert_eq!(vehicle["sourceRecordIndex"]["value"], 4, "GUID order");
    assert_eq!(
        item["entityGuid"]["value"],
        "00000000-0000-0000-0000-000010630405"
    );
    let [port] = item["ports"].as_array().ok_or("rack ports")?.as_slice() else {
        return Err("one declared storage port".into());
    };
    assert_eq!(port["name"]["value"], "storage");
    assert_eq!(port["minSize"]["value"], 1);
    assert_eq!(port["maxSize"]["value"], 3);
    assert_eq!(port["itemClassName"]["value"], "FixtureCargoGrid");
    assert_eq!(port["itemRecordIndex"]["value"], 1, "physical grid index");
    assert_eq!(port["itemRecordIndex"], ship["ports"][0]["itemRecordIndex"]);
    assert_eq!(
        port["itemGuid"]["value"],
        ship["ports"][0]["itemGuid"]["value"]
    );
    assert!(port.get("sourceConstraints").is_none());
    assert_eq!(
        staged.ship_base_facts.len(),
        2,
        "only vehicle roots have base facts"
    );
    assert_eq!(
        staged.cargo_placements.len(),
        2,
        "only the ship installs the grid"
    );
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_item_defaults_retain_port_diagnostics() -> TestResult {
    use std::collections::BTreeMap;

    use p4kx_extraction::Archive;
    use p4kx_testkit::{real_archive_key, real_archive_path, watchdog};

    use crate::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
    use crate::contract_loadout::EntityKind;
    use crate::reduced_basetool::ship_loadout::ReducedLoadout;

    watchdog::start();
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let mut unresolved = BTreeMap::new();
    let mut items = 0;
    let mut bytes = 0;
    let summary = parsed.visit_reduced_loadouts::<Box<dyn std::error::Error>>(
        None,
        |_| Ok(Vec::new()),
        |owner| {
            if let Some(row) = owner
                .row
                .filter(|row| row.entity_kind() == EntityKind::Item)
            {
                items += 1;
                bytes += serde_json::to_vec(&ReducedLoadout::from(row))?.len();
                if row.reportable_issues.is_none() {
                    for issue in row.issues() {
                        *unresolved.entry(*issue).or_insert(0_u32) += 1;
                    }
                }
            }
            Ok(())
        },
    )?;
    assert!(items > 0 && bytes > 0, "expected standalone Item roots");
    assert!(
        summary.dependencies_complete
            && summary.coverage.incomplete_fields.is_empty()
            && unresolved.is_empty(),
        "{items} Items ({bytes} bytes), {} failed dependencies, {} incomplete owners, {unresolved:?}",
        summary.owners_with_incomplete_dependencies,
        summary.coverage.incomplete_fields.len()
    );
    Ok(())
}

fn rack() -> TestEntity {
    TestEntity::new(
        1,
        "FixtureRack",
        "libs/foundry/records/entities/scitem/fixture/rack.xml",
    )
}

fn rack_with_unresolved_defaults() -> TestEntity {
    rack().loadout(TestLoadout::Manual(vec![
        TestLoadoutEntry::reference("reference_slot", 2),
        TestLoadoutEntry::class("class_slot", "FixtureStorage"),
    ]))
}

fn rack_database(rack: &TestEntity) -> DataForgeBuilder {
    p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8)).record(rack.record())
}

#[test]
fn missing_item_xml_preserves_the_diagnostic_even_without_ports() -> TestResult {
    let item = rack().loadout(TestLoadout::Xml("fixture/unavailable.xml".into()));
    let includes = r#"<Loadout><Loadouts>
        <File loadout="one.xml"/><File loadout="two.xml"/>
    </Loadouts></Loadout>"#;
    for builder in [
        ArchiveBuilder::new(),
        ArchiveBuilder::new().entry(TestEntry::stored("Data/fixture/unavailable.xml", includes)),
    ] {
        let scratch = tempfile::tempdir()?;
        let database = TestEntry::stored("Data/Game2.dcb", rack_database(&item).build());
        let staged = super::stage_archive(scratch.path(), &builder.entry(database))?;
        let rows = serde_json::to_value(&staged.loadouts)?;
        let [row] = rows.as_array().ok_or("reduced Loadouts")?.as_slice() else {
            return Err("expected the Item with missing XML".into());
        };
        assert_eq!(row["issues"], json!(["xml_loadout"]));
        assert_eq!(row["ports"], json!([]));
        assert!(row.get("portInventoryMissingSource").is_none());
    }
    Ok(())
}

#[test]
fn item_preserves_verified_unresolved_defaults_and_their_sources() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let database = rack_database(&rack_with_unresolved_defaults());
    let staged = super::stage(scratch.path(), database.build())?;
    let rows = serde_json::to_value(&staged.loadouts)?;
    let [item] = rows.as_array().ok_or("reduced Loadouts")?.as_slice() else {
        return Err("expected the standalone Item".into());
    };
    assert_eq!(item["entityKind"]["value"], "item");
    assert_eq!(
        item["issues"],
        json!(["dangling_reference", "unknown_class"])
    );
    assert!(item.get("portInventoryMissingSource").is_none());
    let [reference, class] = item["ports"]
        .as_array()
        .ok_or("unresolved ports")?
        .as_slice()
    else {
        return Err("expected two unresolved defaults".into());
    };
    assert_eq!(reference["unresolved"], "dangling_reference");
    assert_eq!(
        reference["itemGuid"]["value"],
        "00000000-0000-0000-0000-000000000002"
    );
    assert_eq!(reference["itemGuid"]["containsEncryptedSource"], true);
    assert_eq!(class["unresolved"], "unknown_class");
    assert!(reference.get("itemRecordIndex").is_none());
    assert!(class.get("itemRecordIndex").is_none());
    assert_eq!(class["itemClassName"]["value"], "FixtureStorage");
    assert_eq!(class["itemClassName"]["containsEncryptedSource"], true);
    assert_eq!(staged.ship_base_facts.len(), 0, "Item-only catalog");
    assert_eq!(staged.cargo_placements.len(), 0);
    Ok(())
}

#[test]
fn ambiguous_item_defaults_and_missing_item_implementations_block_publication() -> TestResult {
    let mut ambiguous = rack_database(&rack_with_unresolved_defaults());
    for id in [3, 4] {
        let candidate = TestEntity::new(id, "FixtureStorage", format!("synthetic/{id}.xml"));
        ambiguous = ambiguous.record(candidate.record());
    }
    let implementation = "Scripts/Entities/Vehicles/Implementations/Xml/Subfolder/Unbuilt.xml";
    let missing = rack_with_unresolved_defaults().vehicle(implementation, "");
    let portless = rack()
        .loadout(TestLoadout::Manual(Vec::new()))
        .vehicle(implementation, "");
    for database in [ambiguous, rack_database(&missing), rack_database(&portless)] {
        let scratch = tempfile::tempdir()?;
        let error = super::stage(scratch.path(), database.build())
            .err()
            .ok_or("unverified Item defaults must prevent publication")?;
        assert!(
            matches!(
                error.downcast_ref::<ReducedError>(),
                Some(ReducedError::IncompleteScope("loadouts"))
            ),
            "expected incomplete Loadouts, got {error}"
        );
    }
    Ok(())
}
