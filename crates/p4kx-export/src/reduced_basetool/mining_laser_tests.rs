// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::{Archive, ArchiveWatch};
use p4kx_testkit::{
    DataForgeBuilder, TestEntity, TestInstance, TestStruct, TestType, TestValue, watchdog,
};
use serde_json::{Value, json};

use super::TestResult;
use crate::catalog_queries::equipment::ItemDefinitionSelection;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use crate::guid_text::CatalogGuid;
use crate::reduced_basetool::record_targets::RecordTargets;
use crate::reduced_basetool::{completeness, item_definitions, mining_lasers, schema};

const LASER: &str = "SEntityComponentMiningLaserParams";
const MODIFIERS: &str = "MiningLaserModifiers";
const FILTER: &str = "MiningFilterParams";
const MULTIPLIER: &str = "FloatModifierMultiplicative";

#[test]
fn ship_and_personal_lasers_join_to_items_and_keep_each_component() -> TestResult {
    let mut root = super::component_document(database())?;
    let items = root["catalog"]["definitions"]["items"]["rows"]
        .as_array()
        .ok_or("items")?;
    let rows = root["catalog"]["configurations"]["miningLasers"]["rows"]
        .as_array()
        .ok_or("mining lasers")?;
    assert_eq!(items.len(), 2);
    assert_eq!(rows.len(), 3);
    for item in items {
        let owned: Vec<_> = rows
            .iter()
            .filter(|row| row["ownerGuid"] == item["guid"])
            .collect();
        let count = match item["className"]["value"].as_str() {
            Some("FixtureShipMiningLaser") => 1,
            Some("FixturePersonalMiningLaser") => 2,
            _ => return Err("unrecognised mining laser".into()),
        };
        assert_eq!(owned.len(), count);
        for (index, row) in owned.iter().enumerate() {
            assert_eq!(row["ownerRecordIndex"], item["recordIndex"]);
            assert_eq!(row["componentOrdinal"]["value"], index + 1);
            check_laser(row);
        }
    }

    let schema = schema::basetool_catalog_schema();
    let validator = jsonschema::validator_for(&schema)?;
    let first = &mut root["catalog"]["configurations"]["miningLasers"]["rows"][0];
    first["filterParams"]["value"]["filterModifier"] = json!(40);
    assert!(!validator.is_valid(&root));
    Ok(())
}

fn check_laser(row: &Value) {
    check_hofstede_values(row);
    assert_eq!(row["throttleLerpSpeed"]["value"]["finite"], 7.0);
    assert_eq!(row["usesPowerThrottle"]["value"], false);
    let modifiers = &row["miningLaserModifiers"]["value"];
    assert_eq!(modifiers["isOptimalRateGood"]["value"], true);
    assert_eq!(modifiers["clusterFactorModifier"]["state"], "absent");
    assert_eq!(modifiers["shatterdamageModifier"]["state"], "null");
    let zero = &modifiers["catastrophicChargeWindowRateModifier"]["value"];
    assert_eq!(zero["sourceType"]["value"], MULTIPLIER);
    assert_eq!(
        zero["value"],
        json!({
            "state": "present", "value": {"type": "f32", "finite": 0.0},
            "containsEncryptedSource": true,
        })
    );
    assert!(row.get("globalParams").is_none());
}

fn check_hofstede_values(row: &Value) {
    assert_eq!(row["throttleMinimum"]["value"]["finite"], 0.1);
    let modifiers = &row["miningLaserModifiers"]["value"];
    for (cell, value) in [
        (&modifiers["laserInstability"], 10.0),
        (&modifiers["optimalChargeWindowSizeModifier"], 60.0),
        (&modifiers["resistanceModifier"], -30.0),
        (&modifiers["optimalChargeWindowRateModifier"], 20.0),
        (&row["filterParams"]["value"]["filterModifier"], 40.0),
    ] {
        assert_eq!(cell["value"]["value"]["value"]["finite"], value);
    }
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_mining_lasers_match_item_owners_and_live_hofstede_values() -> TestResult {
    watchdog::start();
    let path = p4kx_testkit::real_archive_path().map_err(|_| "configured Archive")?;
    let archive = Archive::open(path)?;
    let watch = ArchiveWatch::new(&archive);
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let check_live = session
        .build()
        .is_some_and(|build| build.change_number() == "13220821");
    let parsed = session.parsed(None)?;
    let (targets, mut expected) = laser_items(&parsed)?;
    let scratch = tempfile::tempdir()?;
    let table = mining_lasers::collect(&parsed, scratch.path(), None, &targets)?;
    let document: Value = serde_json::from_slice(&serde_json::to_vec(&table)?)?;
    let rows = document["rows"].as_array().ok_or("laser rows")?;
    if rows.is_empty() {
        return Err("no mining laser rows".into());
    }
    let mut hofstede = 0;
    for row in rows {
        let index = row["ownerRecordIndex"]["value"].as_u64().ok_or("index")?;
        let owner = expected
            .get_mut(&u32::try_from(index)?)
            .ok_or("laser missing its item definition")?;
        assert_eq!(row["ownerGuid"]["value"], json!(owner.guid));
        owner.remaining = owner.remaining.checked_sub(1).ok_or("duplicate laser")?;
        if check_live && owner.hofstede {
            check_hofstede_values(row);
            hofstede += 1;
        }
    }
    assert!(expected.values().all(|owner| owner.remaining == 0));
    if check_live {
        assert_eq!(hofstede, 1);
    }
    watch.check().map_err(|_| "Archive changed during read")?;
    Ok(())
}

struct ExpectedOwner {
    guid: CatalogGuid,
    hofstede: bool,
    remaining: usize,
}

type ExpectedLasers = BTreeMap<u32, ExpectedOwner>;

fn laser_items(parsed: &ParsedCatalogQueries<'_>) -> TestResult<(RecordTargets, ExpectedLasers)> {
    let mut counts = BTreeMap::new();
    parsed.with_mining_lasers(
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            for laser in snapshot.rows() {
                let index = laser.owner().record_index().value().ok_or("laser index")?;
                *counts.entry(*index).or_insert(0) += 1;
            }
            Ok(())
        },
    )??;
    let indices: Vec<_> = counts.keys().copied().collect();
    let mut targets = RecordTargets::default();
    let mut expected = BTreeMap::new();
    let summary = parsed.visit_item_definitions(
        ItemDefinitionSelection::RecordIndices(&indices),
        None,
        |index, snapshot| -> TestResult {
            let [item] = snapshot.rows() else {
                return Err("one definition per mining laser owner".into());
            };
            let header = item.source();
            targets.insert(item_definitions::PATH, header)?;
            let reference = header.class_name().value() == Some(&"Mining_Laser_SHIN_Hofstede_S2");
            let count = counts.remove(&index).ok_or("unexpected laser owner")?;
            expected.insert(
                index,
                ExpectedOwner {
                    guid: *header.guid.value().ok_or("laser item GUID")?,
                    hofstede: reference,
                    remaining: count,
                },
            );
            Ok(())
        },
    )?;
    completeness::all_fields(
        item_definitions::PATH,
        summary.availability(),
        summary.coverage(),
    )?;
    if !summary.missing_record_indices().is_empty() {
        return Err("laser owner index outside DataForge".into());
    }
    assert_eq!(summary.owner_count(), expected.len());
    assert_eq!(summary.row_count(), expected.len());
    Ok((targets, expected))
}

fn modifier(value: f32) -> TestValue {
    TestValue::Struct(TestInstance::new(MULTIPLIER).value("value", TestValue::Single(value)))
}

fn laser() -> TestValue {
    let modifiers = TestInstance::new(MODIFIERS)
        .value("isOptimalRateGood", TestValue::Bool(true))
        .value("laserInstability", modifier(10.0))
        .value("optimalChargeWindowSizeModifier", modifier(60.0))
        .value("resistanceModifier", modifier(-30.0))
        .value("shatterdamageModifier", TestValue::Null)
        .value("optimalChargeWindowRateModifier", modifier(20.0))
        .value("catastrophicChargeWindowRateModifier", modifier(0.0));
    let filter = TestInstance::new(FILTER).value("filterModifier", modifier(40.0));
    TestValue::Struct(
        TestInstance::new(LASER)
            .value("throttleLerpSpeed", TestValue::Single(7.0))
            .value("throttleMinimum", TestValue::Single(0.1))
            .value("usesPowerThrottle", TestValue::Bool(false))
            .value("miningLaserModifiers", TestValue::Struct(modifiers))
            .value("filterParams", TestValue::Struct(filter)),
    )
}

fn database() -> Vec<u8> {
    let reference = || TestType::StrongPointer("FloatModifier".into());
    p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .structure(
            TestStruct::new(LASER)
                .parent("DataForgeComponentParams")
                .field("throttleLerpSpeed", TestType::Single)
                .field("throttleMinimum", TestType::Single)
                .field("usesPowerThrottle", TestType::Bool)
                .field("miningLaserModifiers", TestType::Class(MODIFIERS.into()))
                .field("filterParams", TestType::Class(FILTER.into())),
        )
        .structure(
            TestStruct::new(MODIFIERS)
                .field("isOptimalRateGood", TestType::Bool)
                .field("laserInstability", reference())
                .field("optimalChargeWindowSizeModifier", reference())
                .field("resistanceModifier", reference())
                .field("shatterdamageModifier", reference())
                .field("optimalChargeWindowRateModifier", reference())
                .field("catastrophicChargeWindowRateModifier", reference()),
        )
        .structure(TestStruct::new(FILTER).field("filterModifier", reference()))
        .structure(TestStruct::new("FloatModifier"))
        .structure(
            TestStruct::new(MULTIPLIER)
                .parent("FloatModifier")
                .field("value", TestType::Single),
        )
        .record(
            TestEntity::new(
                1,
                "FixtureShipMiningLaser",
                "libs/foundry/records/entities/scitem/ships/weapons/fixture_laser.xml",
            )
            .attach_type("Misc")
            .component(laser())
            .record(),
        )
        .record(
            TestEntity::new(
                2,
                "FixturePersonalMiningLaser",
                "libs/foundry/records/entities/scitem/weapons/fixture_laser.xml",
            )
            .attach_type("Misc")
            .component(laser())
            .component(laser())
            .record(),
        )
        .record(
            TestEntity::new(
                3,
                "Fixture_Template",
                "libs/foundry/records/entities/scitem/ships/weapons/fixture_laser_template.xml",
            )
            .attach_type("Misc")
            .component(laser())
            .record(),
        )
        .build()
}
