// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::path::Path;

use p4kx_extraction::Archive;
use p4kx_testkit::{
    self as testkit, ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestInstance,
    TestStruct, TestType, TestValue,
};
use serde_json::{Value, json};

use super::{power_globals, power_pools, radar::Radar, turret_health};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};

#[path = "../../tests/it/catalog_resource_network_global_fixture.rs"]
mod globals;
#[path = "../../tests/it/catalog_power_pools_fixture.rs"]
mod pools;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

fn with_queries(
    data: Vec<u8>,
    inspect: impl FnOnce(&ParsedCatalogQueries<'_>, &Path) -> TestResult,
) -> TestResult {
    let scratch = tempfile::tempdir()?;
    let path = scratch.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", data).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(testkit::test_key()))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    inspect(&session.parsed(None)?, scratch.path())
}

#[test]
fn signed_counts_and_null_pool_slots_keep_their_order() -> TestResult {
    with_queries(
        pools::database(TestValue::text("Pump")).build(),
        |parsed, scratch| {
            let table = serde_json::to_value(power_pools::collect(parsed, scratch, None)?)?;
            let row = table.pointer("/rows/0").ok_or("pool owner")?;
            assert!(row.get("internalResourceLinks").is_none());
            let setup = row
                .pointer("/resourceNetworkPowerPools/value")
                .ok_or("setup")?;
            assert_eq!(
                setup.pointer("/maxDefaultDistribution/value"),
                Some(&json!(false))
            );
            let items = setup.pointer("/itemPools/value").ok_or("pool slots")?;
            for (path, expected) in [
                ("/0/value/sourceType/value", json!(pools::DYNAMIC)),
                ("/0/value/itemType/value", json!("Fan")),
                ("/0/value/maxItemCount/value", json!(-1)),
                ("/0/value/poolSize/state", json!("absent")),
                ("/1/state", json!("null")),
                ("/2/value/poolSize/value", json!(8)),
                ("/3/value/maxItemCount/value", json!(0)),
                ("/3/value/maxItemCount/containsEncryptedSource", json!(true)),
            ] {
                assert_eq!(items.pointer(path), Some(&expected), "{path}");
            }
            Ok(())
        },
    )
}

#[test]
fn global_values_preserve_order_and_drop_unselected_members() -> TestResult {
    with_queries(globals::database(), |parsed, scratch| {
        let table = serde_json::to_value(power_globals::collect(parsed, scratch, None)?)?;
        let row = table.pointer("/rows/0").ok_or("global owner")?;
        assert_eq!(
            row.pointer("/defaultPowerDistributionParams/value/poolDefaultWeapons/value/finite"),
            Some(&json!(0.5))
        );
        let modifiers = row
            .pointer("/powerParams/value/modifiers/value")
            .ok_or("modifiers")?;
        assert_eq!(
            modifiers.pointer("/0/value/additiveModifier/value"),
            Some(&json!(-2))
        );
        assert_eq!(
            modifiers.pointer("/1/value/additiveModifier/value"),
            Some(&json!(0))
        );
        assert_eq!(
            row.pointer("/maxPowerToCoolantRatio/value/finite"),
            Some(&json!(0.75))
        );
        assert!(row.get("powerBaseConversionRate").is_some());
        assert!(row.get("additionalFields").is_none());
        Ok(())
    })
}

#[test]
fn pilot_permission_distinguishes_false_null_and_missing() -> TestResult {
    for declared in [true, false] {
        with_queries(turrets(declared), |parsed, scratch| {
            let table = serde_json::to_value(turret_health::collect(parsed, scratch, None)?)?;
            let first = table.pointer("/rows/0").ok_or("turret component")?;
            assert_eq!(first.as_object().ok_or("fields")?.len(), 4);
            let flag = first.get("allowVehiclePilot").ok_or("flag")?;
            if declared {
                assert_eq!(flag.get("value"), Some(&Value::Bool(false)));
                assert_eq!(flag.get("state"), Some(&json!("present")));
            } else {
                assert_eq!(flag.get("state"), Some(&json!("absent")));
            }
            assert_eq!(
                table.pointer("/rows/1/allowVehiclePilot/state"),
                Some(&json!("null"))
            );
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn ship_contacts_keep_manual_axes_and_the_sdf_variant() -> TestResult {
    with_queries(ships(), |parsed, _| {
        parsed.with_ship_sources(
            CatalogRecordSelection::All,
            None,
            |snapshot| -> TestResult {
                let [manual, sdf] = snapshot.rows() else {
                    return Err("two physical ships".into());
                };
                let project = |field| -> TestResult<Value> {
                    Ok(serde_json::to_value(Radar::cell("ships", field)?)?)
                };
                let contact = project(manual.radar_properties())?;
                let section = contact
                    .pointer("/value/crossSectionParams/value")
                    .ok_or("manual")?;
                assert_eq!(section.get("type"), Some(&json!("manual")));
                for (axis, expected) in [("x", 12.5), ("y", 0.0), ("z", 8.0)] {
                    assert_eq!(
                        section.pointer(&format!("/crossSection/value/{axis}/value/finite")),
                        Some(&json!(expected))
                    );
                }
                let contact = project(sdf.radar_properties())?;
                assert_eq!(
                    contact.pointer("/value/crossSectionParams/value"),
                    Some(&json!({"type": "sdf"}))
                );
                Ok(())
            },
        )?
    })
}

fn ships() -> Vec<u8> {
    let signature = "SSCSignatureSystemParams";
    let radar = "SSCRadarContactProperites";
    let base = "SSCSignatureSystemCrossSectionParams";
    let manual = "SSCSignatureSystemManualCrossSectionParams";
    let sdf = "SSCSignatureSystemSDFCrossSectionParams";
    let ship = |guid, name, section| {
        let contact =
            TestInstance::new(radar).value("crossSectionParams", TestValue::Struct(section));
        let component =
            TestInstance::new(signature).value("radarProperties", TestValue::Struct(contact));
        TestEntity::new(
            guid,
            name,
            format!("libs/foundry/records/entities/spaceships/{name}.xml"),
        )
        .vehicle("", "")
        .component(TestValue::Struct(component))
        .record()
    };
    let axes = TestInstance::new("Vec3")
        .value("x", TestValue::Single(12.5))
        .value("z", TestValue::Single(8.0));
    testkit::entity_schema(DataForgeBuilder::new().version(8))
        .structure(
            TestStruct::new(signature)
                .parent("DataForgeComponentParams")
                .field("radarProperties", TestType::StrongPointer(radar.to_owned())),
        )
        .structure(TestStruct::new(radar).field(
            "crossSectionParams",
            TestType::StrongPointer(base.to_owned()),
        ))
        .structure(TestStruct::new(base))
        .structure(
            TestStruct::new(manual)
                .parent(base)
                .field("crossSection", TestType::Class("Vec3".to_owned())),
        )
        .structure(TestStruct::new(sdf).parent(base))
        .structure(
            TestStruct::new("Vec3")
                .field("x", TestType::Single)
                .field("y", TestType::Single)
                .field("z", TestType::Single),
        )
        .record(ship(
            1,
            "Manual",
            TestInstance::new(manual).value("crossSection", TestValue::Struct(axes)),
        ))
        .record(ship(2, "Sdf", TestInstance::new(sdf)))
        .build()
}

fn turrets(declared: bool) -> Vec<u8> {
    let remote = "SCItemTurretRemoteParams";
    let turret = "SCItemTurretParams";
    let mut schema = TestStruct::new(remote).field("other", TestType::Bool);
    let mut value = TestInstance::new(remote);
    if declared {
        schema = schema.field("allowVehiclePilot", TestType::Bool);
        value = value.value("allowVehiclePilot", TestValue::Bool(false));
    }
    let entity = TestEntity::new(1, "FixturePilot", "fixtures/pilot.xml");
    let entity = [TestValue::Struct(value), TestValue::Null]
        .into_iter()
        .fold(entity, |owner, pointer| {
            owner.component(TestValue::Struct(
                TestInstance::new(turret).value("remoteTurret", pointer),
            ))
        });
    testkit::entity_schema(DataForgeBuilder::new().version(8))
        .structure(schema)
        .structure(
            TestStruct::new(turret)
                .parent("DataForgeComponentParams")
                .field("remoteTurret", TestType::StrongPointer(remote.to_owned())),
        )
        .record(entity.record())
        .build()
}
