// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{DataForgeBuilder, TestEntity, TestInstance, TestStruct, TestType, TestValue};
use serde_json::{Value, json};

use super::TestResult;

const BOMB: &str = "SCItemBombParams";
const MISSILE: &str = "SCItemMissileParams";
const EXPLOSION: &str = "ExplosionParams";
const DAMAGE: &str = "DamageInfo";

#[test]
fn bombs_join_to_items_and_keep_each_component_and_cell_state() -> TestResult {
    let root = super::component_document(database())?;
    let catalog = &root["catalog"];
    let items = catalog["definitions"]["items"]["rows"]
        .as_array()
        .ok_or("items")?;
    let bomb = items
        .iter()
        .find(|item| item["className"]["value"] == "FixtureBomb")
        .ok_or("bomb item")?;
    let rows = catalog["configurations"]["bombs"]["rows"]
        .as_array()
        .ok_or("bombs")?;
    let [first, second] = rows.as_slice() else {
        return Err("both bomb slots without the template and the missile".into());
    };
    for (row, ordinal) in [(first, 1), (second, 2)] {
        assert_eq!(row["ownerGuid"], bomb["guid"]);
        assert_eq!(row["ownerRecordIndex"], bomb["recordIndex"]);
        assert_eq!(row["componentOrdinal"]["value"], ordinal);
        assert_eq!(row["configuration"]["state"], "present");
        assert_eq!(row["configuration"]["value"]["type"], "bomb");
    }
    check_settings(&first["configuration"]["value"]["value"])?;
    assert_eq!(
        second.pointer("/configuration/value/value/explosionParams/value/damage"),
        Some(&json!({"state": "null", "value": null, "containsEncryptedSource": true})),
        "a null payload stays distinct from an absent one"
    );
    Ok(())
}

#[test]
fn bombs_leave_the_missile_payloads_to_their_own_table() -> TestResult {
    let root = super::component_document(database())?;
    let tables = &root["catalog"]["configurations"];
    let missiles = tables["explosives"]["rows"].as_array().ok_or("missiles")?;
    let [missile] = missiles.as_slice() else {
        return Err("the missile alone".into());
    };
    assert_eq!(missile["configuration"]["value"]["type"], "missile");
    let coverage = root["catalog"]["completeness"]
        .as_array()
        .ok_or("coverage")?;
    for (path, rows, selection) in [
        ("configurations.bombs", 2, "bombItems"),
        ("configurations.explosives", 1, "missileItems"),
    ] {
        assert!(
            coverage.contains(&json!({"path": path, "rows": rows, "selection": selection})),
            "coverage of {path}"
        );
    }
    Ok(())
}

fn check_settings(settings: &Value) -> TestResult {
    let single = |value| {
        json!({
            "state": "present", "value": {"type": "f32", "finite": value},
            "containsEncryptedSource": true,
        })
    };
    let absent = json!({"state": "absent", "value": null, "containsEncryptedSource": true});
    assert_eq!(settings["armTime"], single(1.5));
    assert_eq!(settings["projectileProximity"], absent);
    assert!(settings.get("dragAreaRadius").is_none());
    let explosion = &settings["explosionParams"]["value"];
    assert_eq!(explosion["minRadius"], single(0.0));
    assert_eq!(explosion["maxRadius"], single(20.0));
    assert_eq!(explosion["minPhysRadius"], absent);
    let damage = &explosion["damage"]["value"];
    assert_eq!(damage["type"], "info");
    assert_eq!(damage["value"]["physical"], single(4096.0));
    assert_eq!(damage["value"]["energy"], absent);
    let fields = settings.as_object().ok_or("bomb settings")?;
    assert_eq!(fields.len(), 3, "the fields a missile payload has");
    Ok(())
}

fn ordnance(kind: &str, damage: TestValue) -> TestValue {
    TestValue::Struct(
        TestInstance::new(kind)
            .value("armTime", TestValue::Single(1.5))
            .value(
                "explosionParams",
                TestValue::Struct(
                    TestInstance::new(EXPLOSION)
                        .value("minRadius", TestValue::Single(0.0))
                        .value("maxRadius", TestValue::Single(20.0))
                        .value("damage", damage),
                ),
            ),
    )
}

fn physical_damage() -> TestValue {
    TestValue::Struct(TestInstance::new(DAMAGE).value("DamagePhysical", TestValue::Single(4096.0)))
}

fn database() -> Vec<u8> {
    let ordnance_type = |name| {
        TestStruct::new(name)
            .parent("DataForgeComponentParams")
            .field("armTime", TestType::Single)
            .field("explosionParams", TestType::Class(EXPLOSION.into()))
    };
    let entity = |id, name, file| {
        TestEntity::new(
            id,
            name,
            format!("libs/foundry/records/entities/scitem/ships/weapons/{file}.xml"),
        )
        .attach_type("Misc")
    };
    p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .structure(ordnance_type(BOMB).field("dragAreaRadius", TestType::Single))
        .structure(ordnance_type(MISSILE))
        .structure(
            TestStruct::new(EXPLOSION)
                .field("minRadius", TestType::Single)
                .field("maxRadius", TestType::Single)
                .field("damage", TestType::StrongPointer(DAMAGE.into())),
        )
        .structure(TestStruct::new(DAMAGE).field("DamagePhysical", TestType::Single))
        .record(
            entity(1, "FixtureBomb", "fixture_bomb")
                .component(ordnance(BOMB, physical_damage()))
                .component(ordnance(BOMB, TestValue::Null))
                .record(),
        )
        .record(
            entity(2, "FixtureMissile", "fixture_missile")
                .component(ordnance(MISSILE, physical_damage()))
                .record(),
        )
        .record(
            entity(3, "Fixture_Template", "fixture_bomb_template")
                .component(ordnance(BOMB, physical_damage()))
                .record(),
        )
        .build()
}
