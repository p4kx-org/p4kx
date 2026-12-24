// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::Archive;
use p4kx_testkit::{
    ArchiveBuilder, TestCargoGridLayout, TestEntity, TestEntry, TestInstance, TestLoadout,
    TestLoadoutEntry, TestPort, TestValue, cargo_grid_facility_database,
    cargo_grid_facility_database_for, test_key,
};
use serde_json::Value;

use super::selected_texts::SelectedTexts;
use super::ship_cargo::ShipCargo;
use super::ship_equipment;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};

#[path = "ship_loadout_tests.rs"]
mod loadouts;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_cargo_definitions_publish_capacity_and_restriction_evidence() -> TestResult {
    use std::io::{self, Write};

    use p4kx_extraction::ArchiveWatch;
    use p4kx_testkit::{real_archive_path, watchdog};

    use super::cargo_grids::CargoGrids;

    watchdog::start();
    let path = real_archive_path().map_err(|_| "configured Archive")?;
    let archive = Archive::open(path).map_err(|_| "open installed Archive")?;
    let watch = ArchiveWatch::new(&archive);
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let scratch = tempfile::tempdir()?;
    let (_, rows) = CargoGrids::collect(&parsed, scratch.path(), None)?;
    let output = serde_json::to_value(rows)?;
    let grids = output["rows"].as_array().ok_or("physical grids")?;
    let mut classified = 0;
    let mut available = 0;
    let mut bounds = 0;
    for grid in grids {
        assert_eq!(grid["kind"], "cargoGrid");
        let capacity = &grid["capacity"];
        if capacity["status"] == "available" {
            available += 1;
            assert!(
                capacity["scu"]["value"].is_number(),
                "available grid capacity"
            );
        } else {
            assert!(
                capacity["scu"]["value"].is_null(),
                "unmeasured grid capacity"
            );
        }
        if grid["miningOnly"]["value"].is_boolean() {
            classified += 1;
        }
        if grid["minPermittedItemSize"]["value"].is_object()
            && grid["maxPermittedItemSize"]["value"].is_object()
        {
            bounds += 1;
            assert!(
                grid["interiorDimensions"]["value"].is_object(),
                "open storage dimensions"
            );
        }
    }
    watch
        .check()
        .map_err(|_| "Archive changed during cargo survey")?;
    writeln!(
        io::stdout().lock(),
        "grids={} available={available} classified={classified} bounds={bounds}",
        grids.len()
    )?;
    assert!(
        available > 0 && classified > 0 && bounds > 0,
        "archive covers open freight"
    );
    Ok(())
}

const STANDARD: u128 = 0x1063_0401;
const STORAGE: u128 = 0x1063_0402;
const MINING: u128 = 0x1063_0414;
const SPARE: u128 = 0x1063_0415;
const MIXED: u128 = 0x1063_0416;
const MIXED_GUID: &str = "00000000-0000-0000-0000-000010630416";
const PORTS: [(&str, u128); 3] = [
    ("grid_1", STANDARD),
    ("grid_2", STANDARD),
    ("mining_grid", MINING),
];

fn stage(scratch: &Path, database: Vec<u8>) -> TestResult<ship_equipment::ShipEquipment> {
    stage_entry(
        scratch,
        TestEntry::stored("Data/Game2.dcb", database).encrypted(),
    )
}

fn stage_entry(scratch: &Path, entry: TestEntry) -> TestResult<ship_equipment::ShipEquipment> {
    stage_archive(scratch, &ArchiveBuilder::new().entry(entry))
}

fn stage_archive(
    scratch: &Path,
    builder: &ArchiveBuilder,
) -> TestResult<ship_equipment::ShipEquipment> {
    let path = scratch.join("Data.p4k");
    builder.write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(test_key()))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let cargo = parsed.with_ship_sources(CatalogRecordSelection::All, None, |snapshot| {
        snapshot
            .rows()
            .iter()
            .filter_map(|ship| {
                let facts = ship.base_facts();
                facts
                    .ship_record_index()
                    .value()
                    .copied()
                    .map(|index| (index, ShipCargo::from(facts)))
            })
            .collect()
    })?;
    let (staged, _) =
        ship_equipment::collect(&parsed, scratch, None, cargo, &mut SelectedTexts::default())?;
    Ok(staged)
}

#[test]
fn inventory_only_grid_keeps_bounds_and_counts_each_mount_without_guessing_restrictions()
-> TestResult {
    for (always_open, exclude_cargo) in [(false, false), (true, false), (false, true)] {
        let scratch = tempfile::tempdir()?;
        let database = cargo_grid_facility_database_for(TestCargoGridLayout::InventoryOnly {
            always_open,
            exclude_cargo,
        })
        .record(
            TestEntity::new(
                SPARE,
                "OtherStorage",
                "libs/foundry/records/entities/scitem/fixture/other.xml",
            )
            .attach_type("Backpack")
            .container(STORAGE)
            .record(),
        );
        let staged = stage(scratch.path(), database.build())?;
        let grids = serde_json::to_value(&staged.cargo_grids)?;
        assert_eq!(staged.cargo_grids.len(), 1);
        assert_eq!(staged.cargo_placements.len(), 2);
        let grid = grids.pointer("/rows/0").ok_or("inventory grid")?;
        assert_eq!(
            grid["sourceType"]["value"],
            "SCItemInventoryContainerComponentParams"
        );
        assert_eq!(grid["capacity"]["status"], "available");
        assert_eq!(grid["capacity"]["scu"]["value"], 2.0);
        assert_eq!(
            grid["interiorDimensions"]["value"]["z"]["value"]["finite"],
            2.5
        );
        assert_eq!(
            grid["minPermittedItemSize"]["value"]["x"]["value"]["finite"],
            1.25
        );
        assert_eq!(
            grid["maxPermittedItemSize"]["value"]["x"]["value"]["finite"],
            2.5
        );
        let facts = serde_json::to_value(&staged.ship_base_facts)?;
        let cargo = facts.pointer("/rows/0/cargo").ok_or("inventory cargo")?;
        assert_eq!(cargo["scuComplete"], true);
        assert_eq!(cargo["scu"]["value"], 4.0);
        assert_eq!(cargo["freight"]["complete"], !exclude_cargo);
        if exclude_cargo {
            assert_eq!(grid["miningOnly"]["state"], "absent");
            assert!(cargo["freight"]["scu"].is_null(), "unclassified grid");
        } else {
            assert_eq!(grid["miningOnly"]["value"], false);
            assert_eq!(grid["miningOnly"]["containsEncryptedSource"], true);
            assert_eq!(cargo["freight"]["scu"], 4.0);
        }
    }
    Ok(())
}

#[test]
fn cargo_completeness_distinguishes_unresolved_grid_ports_from_unrelated_ports() -> TestResult {
    for (kind, complete) in [("CargoGrid", false), ("Cargo", false), ("Paints", true)] {
        let scratch = tempfile::tempdir()?;
        let ship = TestEntity::new(
            MIXED,
            "FixtureHost",
            "libs/foundry/records/entities/spaceships/fixture_host.xml",
        )
        .vehicle("", "")
        .port(TestPort::new("one"))
        .port(TestPort::new("two").item_type::<&str>(kind, []))
        .loadout(TestLoadout::Manual(vec![
            TestLoadoutEntry::reference("one", STANDARD),
            TestLoadoutEntry::class("two", "MissingEntity"),
        ]));
        let database = cargo_grid_facility_database().record(ship.record());
        let entry = TestEntry::stored("Data/Game2.dcb", database.build());
        let staged = stage_entry(scratch.path(), entry)?;
        let facts = serde_json::to_value(&staged.ship_base_facts)?;
        let row = mixed_ship(&facts)?;
        let cargo = &row["cargo"];
        assert_eq!(cargo["unresolvedLoadout"], true);
        assert_eq!(cargo["scu"]["value"], 2.0);
        assert_eq!(cargo["scuComplete"], complete, "{kind}");
        assert_eq!(cargo["freight"]["complete"], complete, "{kind}");
        assert_eq!(cargo["freight"]["observedScu"], 2.0);
        assert_eq!(cargo["freight"]["scu"].as_f64(), complete.then_some(2.0));
        for field in ["scu", "gridsWithIssue", "freight"] {
            assert_eq!(
                cargo[field].get("containsEncryptedSource"),
                Some(&Value::Null),
                "{kind} {field}"
            );
        }
        assert_eq!(
            cargo["mounts"][0]["position"]["containsEncryptedSource"],
            false
        );
    }
    Ok(())
}

#[test]
fn unresolved_cargo_without_a_grid_has_no_observed_lower_bound() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let ship = TestEntity::new(
        MIXED,
        "FixtureHost",
        "libs/foundry/records/entities/spaceships/fixture_host.xml",
    )
    .vehicle("", "")
    .port(TestPort::new("missing").item_type::<&str>("CargoGrid", []))
    .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::class(
        "missing",
        "MissingEntity",
    )]));
    let database = cargo_grid_facility_database().record(ship.record());
    let staged = stage(scratch.path(), database.build())?;
    let facts = serde_json::to_value(&staged.ship_base_facts)?;
    let freight = &mixed_ship(&facts)?["cargo"]["freight"];
    assert_eq!(freight["complete"], false);
    assert_eq!(freight.get("observedScu"), Some(&Value::Null));
    assert_eq!(freight.get("scu"), Some(&Value::Null));
    Ok(())
}

#[test]
fn complete_cargo_carries_the_source_marker_through_every_mount_and_total() -> TestResult {
    for encrypted in [false, true] {
        let scratch = tempfile::tempdir()?;
        let entry = TestEntry::stored("Data/Game2.dcb", database());
        let staged = stage_entry(
            scratch.path(),
            if encrypted { entry.encrypted() } else { entry },
        )?;
        let facts = serde_json::to_value(&staged.ship_base_facts)?;
        let cargo = &mixed_ship(&facts)?["cargo"];
        for field in ["scu", "gridsWithIssue", "freight"] {
            assert_eq!(
                cargo[field]["containsEncryptedSource"], encrypted,
                "{field}"
            );
        }
        let mounts = cargo["mounts"].as_array().ok_or("physical mounts")?;
        assert_eq!(mounts.len(), PORTS.len());
        for mount in mounts {
            for field in ["position", "capacityScu"] {
                assert_eq!(
                    mount[field]["containsEncryptedSource"], encrypted,
                    "{field}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn mixed_ship_keeps_physical_mounts_and_unmounted_definitions_and_separates_freight() -> TestResult
{
    let scratch = tempfile::tempdir()?;
    let staged = stage(scratch.path(), database())?;
    assert_eq!(staged.loadouts.len(), 2, "the grids declare no ports");
    assert_eq!(
        staged.cargo_grids.len(),
        3,
        "the definition survey includes an unmounted grid"
    );
    assert_eq!(
        staged.cargo_placements.len(),
        5,
        "each resolved physical occurrence remains"
    );
    verify_ship(&serde_json::to_value(&staged.ship_base_facts)?)?;
    verify_loadout(&serde_json::to_value(&staged.loadouts)?)?;
    Ok(())
}

fn mixed_ship(facts: &Value) -> TestResult<&Value> {
    let rows = facts
        .pointer("/rows")
        .and_then(Value::as_array)
        .ok_or("ShipBaseFacts rows")?;
    rows.iter()
        .find(|row| row.pointer("/shipGuid/value").and_then(Value::as_str) == Some(MIXED_GUID))
        .ok_or_else(|| "mixed ship base facts".into())
}

fn verify_ship(facts: &Value) -> TestResult {
    let mixed = mixed_ship(facts)?;
    assert_eq!(
        mixed.pointer("/cargo/scu/value").and_then(Value::as_f64),
        Some(6.0)
    );
    assert_eq!(
        mixed.pointer("/cargo/freight/scu").and_then(Value::as_f64),
        Some(4.0)
    );
    assert_eq!(
        mixed
            .pointer("/cargo/freight/complete")
            .and_then(Value::as_bool),
        Some(true)
    );
    assert_eq!(
        mixed
            .pointer("/cargo/freight/containsEncryptedSource")
            .and_then(Value::as_bool),
        Some(true)
    );
    for (index, port) in [0, 1, 2].into_iter().enumerate() {
        let path = format!("/cargo/mounts/{index}/position/value/portOrdinals/0");
        assert_eq!(mixed.pointer(&path).and_then(Value::as_u64), Some(port));
    }
    Ok(())
}

fn verify_loadout(loadouts: &Value) -> TestResult {
    let rows = loadouts.as_array().ok_or("Loadout rows")?;
    let mixed = rows
        .iter()
        .find(|row| row.pointer("/entityGuid/value").and_then(Value::as_str) == Some(MIXED_GUID))
        .ok_or("mixed ship loadout")?;
    assert_eq!(
        mixed.pointer("/entityKind/value").and_then(Value::as_str),
        Some("ship")
    );
    assert_eq!(
        mixed
            .pointer("/ports/2/itemClassName/value")
            .and_then(Value::as_str),
        Some("FixtureMiningGrid")
    );
    assert!(
        mixed.pointer("/ports/2/sourceConstraints").is_none(),
        "the reduced port omits source constraints"
    );
    Ok(())
}

#[test]
fn separate_crafting_from_freight_and_mining() -> TestResult {
    let ports = [
        ("main_1", STANDARD),
        ("main_2", STANDARD),
        ("main_3", STANDARD),
        ("main_4", STANDARD),
        ("main_5", STANDARD),
        ("main_6", STANDARD),
        ("tool", SPARE),
    ];
    for (class, mounts, expected) in [
        (
            "Fixture_FPSCraftingBench_CargoGridEntity",
            ports.as_slice(),
            [12.0, 2.0, 0.0],
        ),
        (
            "Fixture_ItemFabricator_CargoGrid",
            &ports[6..],
            [0.0, 2.0, 0.0],
        ),
        (
            "Fixture_Workbench_Grid",
            &[("tool", SPARE), ("ore", MINING)],
            [0.0, 2.0, 2.0],
        ),
        (
            "Fixture_NonFabricator_CargoGrid",
            &ports[6..],
            [2.0, 0.0, 0.0],
        ),
    ] {
        let scratch = tempfile::tempdir()?;
        let staged = stage(scratch.path(), ship_database(mounts, class, false))?;
        let facts = serde_json::to_value(&staged.ship_base_facts)?;
        let cargo = &mixed_ship(&facts)?["cargo"];
        assert_eq!(cargo["scu"]["value"], expected.iter().sum::<f64>());
        for (role, amount) in ["freight", "crafting", "mining"].into_iter().zip(expected) {
            assert_eq!(cargo[role]["scu"], amount, "{class} {role}");
            assert_eq!(cargo[role]["observedScu"], amount);
            assert_eq!(cargo[role]["complete"], true);
            assert_eq!(cargo[role]["autoLoadEligible"], role == "freight");
            assert_eq!(cargo[role]["containsEncryptedSource"], true);
        }
    }
    Ok(())
}

#[test]
fn conflicting_mining_and_fabricator_evidence_keeps_only_the_installed_total() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let input = ship_database(&[("tool", SPARE)], "Fixture_Fabricator_Grid", true);
    let staged = stage(scratch.path(), input)?;
    let facts = serde_json::to_value(&staged.ship_base_facts)?;
    let cargo = &mixed_ship(&facts)?["cargo"];
    assert_eq!(cargo["scu"]["value"], 2.0);
    for role in ["freight", "crafting", "mining"] {
        assert_eq!(cargo[role]["complete"], false);
        assert_eq!(cargo[role]["scu"], Value::Null);
        assert_eq!(cargo[role]["observedScu"], Value::Null);
    }
    Ok(())
}

fn database() -> Vec<u8> {
    ship_database(&PORTS, "FixtureUninstalledGrid", false)
}

fn ship_database(ports: &[(&str, u128)], spare: &str, spare_mining: bool) -> Vec<u8> {
    let mounts = ports
        .iter()
        .copied()
        .map(|(port, guid)| TestLoadoutEntry::reference(port, guid))
        .collect();
    let mixed_ship = ports.iter().copied().fold(
        TestEntity::new(
            MIXED,
            "FixtureMixedCargoHost",
            "libs/foundry/records/entities/spaceships/fixture_mixed_cargo_host.xml",
        )
        .vehicle("", "")
        .loadout(TestLoadout::Manual(mounts)),
        |ship, (port, _)| ship.port(TestPort::new(port)),
    );
    cargo_grid_facility_database()
        .record(grid(MINING, "FixtureMiningGrid", true).record())
        .record(grid(SPARE, spare, spare_mining).record())
        .record(mixed_ship.record())
        .build()
}

fn grid(guid: u128, class: &str, mining: bool) -> TestEntity {
    TestEntity::new(
        guid,
        class,
        format!("libs/foundry/records/entities/scitem/fixture/{class}.xml"),
    )
    .attach_type("CargoGrid")
    .container(STORAGE)
    .component(TestValue::Struct(
        TestInstance::new("SCItemCargoGridParams")
            .value("miningOnly", TestValue::Bool(mining))
            .value("invisible", TestValue::Bool(false)),
    ))
}
