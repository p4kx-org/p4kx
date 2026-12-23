// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs::File;
use std::path::Path;
use std::time::UNIX_EPOCH;

use p4kx_extraction::{Archive, ArchiveWatch};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestInstance, TestStruct, TestType,
    TestValue,
};
use serde_json::{Value, json};

use super::TestResult;
use crate::{BasetoolCatalogOptions, CatalogFile};

const CONTAINER: &str = "SAmmoContainerComponentParams";
const CONFIG: &str = "SCItemMissileParams";
const ORDINARY: &str = "SExplosiveOrdnanceParams";
const GUIDANCE: &str = "SGuidanceAndControlParams";
const TARGETING: &str = "STargetingParams";
const EXPLOSION: &str = "ExplosionParams";

#[path = "bomb_tests.rs"]
mod bombs;
#[path = "mining_laser_tests.rs"]
mod mining_lasers;

fn component_archive(scratch: &Path, data: Vec<u8>) -> TestResult<Archive> {
    let input = scratch.join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", data).encrypted())
        .write_to(&input)?;
    Ok(Archive::open_with_key(
        input,
        Some(p4kx_testkit::test_key()),
    )?)
}

fn component_document(data: Vec<u8>) -> TestResult<Value> {
    let scratch = tempfile::tempdir()?;
    let archive = component_archive(scratch.path(), data)?;
    let output = scratch.path().join("catalog.json.zst");
    let (_, file) = crate::write_basetool_catalog_file(
        &archive,
        &BasetoolCatalogOptions::new(UNIX_EPOCH),
        scratch.path(),
        || CatalogFile::create(&output),
    )?;
    file.commit_if_current(&ArchiveWatch::new(&archive))?;
    let payload = zstd::decode_all(File::open(output)?)?;
    let root: Value = serde_json::from_slice(&payload)?;
    let schema = super::super::schema::basetool_catalog_schema();
    jsonschema::validator_for(&schema)?
        .validate(&root)
        .map_err(|error| error.to_string())?;
    Ok(root)
}

#[test]
fn selected_component_rows_preserve_physical_slots_and_cell_states() -> TestResult {
    let root = component_document(database())?;
    let tables = &root["catalog"]["configurations"];
    let rows = tables["ammoContainers"]["rows"]
        .as_array()
        .ok_or("containers")?;
    let [first, second] = rows.as_slice() else {
        return Err("two physical containers".into());
    };
    assert_eq!(first["ownerGuid"], second["ownerGuid"]);
    assert_eq!(first["ownerRecordIndex"], second["ownerRecordIndex"]);
    assert_ne!(first["componentOrdinal"], second["componentOrdinal"]);
    assert_eq!(first["initialAmmoCount"]["state"], "absent");
    assert_eq!(
        first["maxAmmoCount"],
        json!({
            "state": "present", "value": 0, "containsEncryptedSource": true,
        })
    );
    assert_eq!(second["maxAmmoCount"]["value"], 1);
    assert_eq!(second["maxRestockCount"]["value"], 0);
    assert_eq!(first.as_object().ok_or("container row")?.len(), 6);

    check_pair(tables)
}

fn check_pair(tables: &Value) -> TestResult {
    let configs = tables["missileConfigurations"]["rows"]
        .as_array()
        .ok_or("configs")?;
    let payloads = tables["explosives"]["rows"].as_array().ok_or("payloads")?;
    assert_eq!(configs.len(), 2);
    assert_eq!(configs.len(), payloads.len(), "unrelated variants excluded");
    for (config, payload) in configs.iter().zip(payloads) {
        for key in ["ownerGuid", "ownerRecordIndex", "componentOrdinal"] {
            assert_eq!(config[key], payload[key]);
            assert_eq!(config[key]["state"], "present");
        }
        let guidance = &config["guidance"]["value"];
        assert_eq!(guidance["linearSpeed"]["value"]["finite"], 0.0);
        assert_eq!(guidance["boostPhaseDuration"]["state"], "absent");
        assert!(guidance.get("pidIntegralTerm").is_none());
        assert!(config.get("shake").is_none());
        assert_eq!(
            config["targeting"]["value"]["lockTime"]["value"]["finite"],
            0.0
        );
        let variant = &payload["configuration"]["value"];
        assert_eq!(variant["type"], "missile");
        let params = &variant["value"]["explosionParams"]["value"];
        assert_eq!(params["minRadius"]["state"], "absent");
        assert_eq!(params["maxRadius"]["value"]["finite"], 0.0);
        assert_eq!(params["damage"]["value"]["type"], "info");
        assert_eq!(
            params["damage"]["value"]["value"]["physical"]["value"]["finite"],
            0.0
        );
    }
    Ok(())
}

fn config() -> TestValue {
    TestValue::Struct(
        TestInstance::new(CONFIG)
            .value(
                "GCSParams",
                TestValue::Struct(
                    TestInstance::new(GUIDANCE).value("linearSpeed", TestValue::Single(0.0)),
                ),
            )
            .value(
                "targetingParams",
                TestValue::Struct(
                    TestInstance::new(TARGETING).value("lockTime", TestValue::Single(0.0)),
                ),
            )
            .value(
                "explosionParams",
                TestValue::Struct(
                    TestInstance::new(EXPLOSION)
                        .value("maxRadius", TestValue::Single(0.0))
                        .value(
                            "damage",
                            TestValue::Struct(
                                TestInstance::new("DamageInfo")
                                    .value("DamagePhysical", TestValue::Single(0.0)),
                            ),
                        ),
                ),
            ),
    )
}

fn database() -> Vec<u8> {
    let component = |name| TestStruct::new(name).parent("DataForgeComponentParams");
    let count = |value| {
        TestValue::Struct(
            TestInstance::new(CONTAINER)
                .value("maxAmmoCount", TestValue::Int32(value))
                .value("maxRestockCount", TestValue::UInt32(0)),
        )
    };
    p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .structure(
            component(CONTAINER)
                .field("maxAmmoCount", TestType::Int32)
                .field("maxRestockCount", TestType::UInt32),
        )
        .structure(
            component(CONFIG)
                .field("GCSParams", TestType::Class(GUIDANCE.into()))
                .field("targetingParams", TestType::Class(TARGETING.into()))
                .field("explosionParams", TestType::Class(EXPLOSION.into())),
        )
        .structure(component(ORDINARY))
        .structure(TestStruct::new(GUIDANCE).field("linearSpeed", TestType::Single))
        .structure(TestStruct::new(TARGETING).field("lockTime", TestType::Single))
        .structure(
            TestStruct::new(EXPLOSION)
                .field("maxRadius", TestType::Single)
                .field("damage", TestType::StrongPointer("DamageInfo".into())),
        )
        .structure(TestStruct::new("DamageInfo").field("DamagePhysical", TestType::Single))
        .record(
            TestEntity::new(
                1,
                "FixtureSlots",
                "libs/foundry/records/entities/scitem/fixture/slots.xml",
            )
            .attach_type("Misc")
            .component(count(0))
            .component(config())
            .component(TestValue::Struct(TestInstance::new(ORDINARY)))
            .component(count(1))
            .component(config())
            .record(),
        )
        .build()
}
