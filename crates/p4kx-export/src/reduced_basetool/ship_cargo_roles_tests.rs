// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{TestEntity, TestLoadout, TestLoadoutEntry};
use serde_json::Value;

use super::{MINING, MIXED, MIXED_GUID, SPARE, STANDARD, TestResult};

#[test]
fn empty_cargo_requires_a_cycle_to_repeat_the_same_physical_record() -> TestResult {
    for (target, complete) in [("Laser", true), ("Other", false)] {
        let scratch = tempfile::tempdir()?;
        let ship = TestEntity::new(
            MIXED,
            "FixtureHost",
            "libs/foundry/records/entities/spaceships/fixture_host.xml",
        )
        .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::class(
            "tool", "Laser",
        )]));
        let laser = TestEntity::new(
            SPARE,
            "Laser",
            "libs/foundry/records/entities/scitem/laser.xml",
        )
        .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::class(
            "laser", target,
        )]));
        let other = TestEntity::new(
            SPARE,
            "Other",
            "libs/foundry/records/entities/scitem/other.xml",
        )
        .attach_type("CargoGrid");
        let database = p4kx_testkit::cargo_grid_facility_database()
            .record(ship.record())
            .record(laser.record())
            .record(other.record());
        let staged = super::stage(scratch.path(), database.build())?;
        super::assert_empty_cargo(&staged, complete)?;
    }
    Ok(())
}

#[test]
fn mixed_ship_keeps_physical_mounts_and_unmounted_definitions_and_separates_freight() -> TestResult
{
    let scratch = tempfile::tempdir()?;
    let staged = super::stage(scratch.path(), super::database())?;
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

fn verify_ship(facts: &Value) -> TestResult {
    let mixed = super::mixed_ship(facts)?;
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
        let staged = super::stage(scratch.path(), super::ship_database(mounts, class, false))?;
        let facts = serde_json::to_value(&staged.ship_base_facts)?;
        let cargo = &super::mixed_ship(&facts)?["cargo"];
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
    let input = super::ship_database(&[("tool", SPARE)], "Fixture_Fabricator_Grid", true);
    let staged = super::stage(scratch.path(), input)?;
    let facts = serde_json::to_value(&staged.ship_base_facts)?;
    let cargo = &super::mixed_ship(&facts)?["cargo"];
    assert_eq!(cargo["scu"]["value"], 2.0);
    for role in ["freight", "crafting", "mining"] {
        assert_eq!(cargo[role]["complete"], false);
        assert_eq!(cargo[role]["scu"], Value::Null);
        assert_eq!(cargo[role]["observedScu"], Value::Null);
    }
    Ok(())
}
