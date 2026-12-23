// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_testkit::{
    DataForgeBuilder, TestEntity, TestInstance, TestRecord, TestStruct, TestType, TestValue,
};
use serde_json::{Value, json};

use super::TestResult;
use crate::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession, ParsedCatalogQueries};
use crate::reduced_basetool::explosive_payloads::{self, BOMBS};
use crate::reduced_basetool::record_targets::RecordTargets;
use crate::reduced_basetool::selected_texts::SelectedTexts;
use crate::reduced_basetool::{ReducedError, item_definitions, missile_tables};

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

#[test]
fn an_undeclared_bomb_type_is_absent_beside_declared_missiles() -> TestResult {
    let data = schema(&[MISSILE]).record(missile()).build();
    let root = super::component_document(data)?;
    let tables = &root["catalog"]["configurations"];
    assert_eq!(
        tables["bombs"],
        json!({"availability": "absent", "rows": []})
    );
    assert_eq!(tables["explosives"]["availability"], "available");
    Ok(())
}

#[test]
fn missile_availability_tracks_its_own_declaration_beside_bombs() -> TestResult {
    for (types, expected) in [(&[BOMB][..], "absent"), (&[BOMB, MISSILE], "available")] {
        let root = super::component_document(schema(types).record(bomb(1)).build())?;
        let tables = &root["catalog"]["configurations"];
        assert_eq!(tables["bombs"]["availability"], "available");
        for table in ["missileConfigurations", "explosives"] {
            assert_eq!(
                tables[table],
                json!({"availability": expected, "rows": []}),
                "{table}"
            );
        }
    }
    Ok(())
}

#[test]
fn a_declared_bomb_type_without_an_exported_item_stays_available() -> TestResult {
    let data = schema(&[BOMB]).record(template()).build();
    let root = super::component_document(data)?;
    assert_eq!(
        root["catalog"]["configurations"]["bombs"],
        json!({"availability": "available", "rows": []})
    );
    Ok(())
}

#[test]
fn a_bomb_owner_must_have_the_guid_of_the_item_at_its_record() -> TestResult {
    let foreign = schema(&[BOMB]).record(bomb(9)).build();
    let items = with_queries(foreign, |parsed, scratch| {
        let texts = &mut SelectedTexts::default();
        let none = RecordTargets::default();
        Ok(item_definitions::collect(parsed, scratch, None, texts, &none)?.targets)
    })?;
    let local = schema(&[BOMB]).record(bomb(1)).build();
    with_queries(local, |parsed, scratch| {
        let configs = missile_tables::collect(parsed, scratch, None, &items)?;
        let result = explosive_payloads::collect(parsed, scratch, None, &items, &configs);
        assert!(matches!(
            result,
            Err(ReducedError::UnresolvedRecordLink {
                path: BOMBS,
                index: 0
            })
        ));
        Ok(())
    })
}

fn with_queries<T>(
    data: Vec<u8>,
    inspect: impl FnOnce(&ParsedCatalogQueries<'_>, &Path) -> TestResult<T>,
) -> TestResult<T> {
    let scratch = tempfile::tempdir()?;
    let archive = super::component_archive(scratch.path(), data)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    inspect(&session.parsed(None)?, scratch.path())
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

#[must_use]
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

#[must_use]
fn physical_damage() -> TestValue {
    TestValue::Struct(TestInstance::new(DAMAGE).value("DamagePhysical", TestValue::Single(4096.0)))
}

#[must_use]
fn database() -> Vec<u8> {
    schema(&[BOMB, MISSILE])
        .record(bomb(1))
        .record(missile())
        .record(template())
        .build()
}

#[must_use]
fn bomb(guid: u128) -> TestRecord {
    entity(guid, "FixtureBomb", "fixture_bomb")
        .component(ordnance(BOMB, physical_damage()))
        .component(ordnance(BOMB, TestValue::Null))
        .record()
}

#[must_use]
fn missile() -> TestRecord {
    entity(2, "FixtureMissile", "fixture_missile")
        .component(ordnance(MISSILE, physical_damage()))
        .record()
}

#[must_use]
fn template() -> TestRecord {
    entity(3, "Fixture_Template", "fixture_bomb_template")
        .component(ordnance(BOMB, physical_damage()))
        .record()
}

#[must_use]
fn entity(guid: u128, name: &str, file: &str) -> TestEntity {
    let path = format!("libs/foundry/records/entities/scitem/ships/weapons/{file}.xml");
    TestEntity::new(guid, name, path).attach_type("Misc")
}

/// Declares the given ordnance components beside the shared entity types.
#[must_use]
fn schema(ordnance: &[&str]) -> DataForgeBuilder {
    let shared = p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .structure(
            TestStruct::new(EXPLOSION)
                .field("minRadius", TestType::Single)
                .field("maxRadius", TestType::Single)
                .field("damage", TestType::StrongPointer(DAMAGE.into())),
        )
        .structure(TestStruct::new(DAMAGE).field("DamagePhysical", TestType::Single));
    ordnance.iter().fold(shared, |builder, name| {
        builder.structure(
            TestStruct::new(*name)
                .parent("DataForgeComponentParams")
                .field("armTime", TestType::Single)
                .field("explosionParams", TestType::Class(EXPLOSION.into()))
                .field("dragAreaRadius", TestType::Single),
        )
    })
}
