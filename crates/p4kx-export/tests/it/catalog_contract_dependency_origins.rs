// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession, ContractKey};
use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_testkit::{ArchiveBuilder, TestEntry, TestInstance, TestRecord, TestValue};
use serde_json::Value;

use super::{TestResult, field_origin, full_catalog, markers};
use crate::health_origin_assertions as proof;
use crate::mission_property_sets_fixture as sets;
use crate::mission_values_fixture::{self as values, AutoLayout};

const CONTRACT: &str = "88000000-0000-4000-8000-000000000001";

fn database() -> Vec<u8> {
    let invalid = TestValue::Raw(
        [u32::MAX - 1, 9]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect(),
    );
    let linked = TestInstance::new("DependentMissionProperty")
        .value("property", TestValue::pointer("local"))
        .value(
            "values",
            TestValue::Array(vec![
                TestValue::pointer("option"),
                TestValue::Null,
                TestValue::pointer("option"),
            ]),
        );
    let unresolved = TestInstance::new("DependentMissionProperty")
        .value("property", TestValue::pointer("foreign"))
        .value("values", TestValue::Array(vec![invalid]));
    let option = TestInstance::new("MissionPropertyValueOption_StringHash")
        .named("option")
        .value("value", TestValue::text("Small"))
        .value(
            "dependentProperties",
            TestValue::Array(vec![
                TestValue::Struct(linked),
                TestValue::Struct(unresolved),
            ]),
        );
    let property = TestInstance::new("MissionProperty")
        .named("local")
        .value("missionVariableName", TestValue::text("Size"))
        .value(
            "value",
            TestValue::Struct(
                TestInstance::new("MissionPropertyValue_StringHash")
                    .value("options", TestValue::Array(vec![TestValue::Struct(option)])),
            ),
        );
    let generator = sets::generator([
        sets::parameters(vec![TestValue::Struct(property)]),
        TestValue::Null,
        TestValue::Null,
    ]);
    let foreign = TestRecord::new(
        crate::scoped_fixture::TEMPLATE,
        "ContractTemplate",
        "ContractTemplate.Foreign",
        "libs/foundry/records/contracts/contracttemplates/foreign.xml",
    )
    .value(
        "contractProperties",
        TestValue::Array(vec![TestValue::Struct(
            TestInstance::new("MissionProperty").named("foreign"),
        )]),
    );
    values::schema_builder(AutoLayout::Authored)
        .record(foreign)
        .record(generator)
        .build()
}

#[test]
fn dependency_targets_keep_per_field_origins_in_both_profiles_and_the_sdk() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database()).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let full = full_catalog(&archive)?;
    let mut options = crate::commodity_v3_fixture::options();
    options.publication_mode = p4kx_export::CatalogPublicationMode::DiagnosticPartial;
    let built = p4kx_export::build_catalog(&archive, &options)?;
    let marker: Value = serde_json::from_slice(built.json())?;
    assert_eq!(
        marker["catalog"]["missionPropertySets"],
        markers(&full["missionPropertySets"])?,
        "Full and marker agree for all dependency links"
    );
    let property = values::generator_value(&full, "Size")?;
    let option = proof::at(property, "/options/0")?;
    verify_targets(option)?;
    verify_roles(&full, option)?;
    let entry = DataForgeEntry::read(&archive)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?;
    let parsed = session.parsed(None)?;
    parsed.with_contract_summary(
        ContractKey::new(CONTRACT.parse()?, None),
        None,
        |summary| -> TestResult {
            let sets = serde_json::to_value(&summary.location_sets)?;
            let slot = sets
                .as_array()
                .ok_or("sets")?
                .iter()
                .find_map(|set| set.pointer("/properties/0/stringOptions/0"))
                .ok_or("summary option")?;
            assert_eq!(
                slot,
                &markers(option)?,
                "the summary retains each link marker"
            );
            Ok(())
        },
    )??;
    Ok(())
}

fn verify_targets(option: &Value) -> TestResult {
    let links = proof::at(option, "/dependentProperties")?;
    for (path, expected) in [
        ("/0/property/variable", "Size"),
        ("/0/values/0/status", "resolved"),
        ("/1/property/status", "outsideOwner"),
        ("/1/values/0/status", "missingTarget"),
    ] {
        assert_eq!(proof::at(links, path)?, expected, "{path}");
    }
    check_leaves(option, links, "/dependentProperties")?;
    let refs = |suffix: &str| -> TestResult<&Value> {
        proof::at(
            field_origin(option, &format!("/dependentProperties/{suffix}"))?,
            "/sourceUsesRefs",
        )
    };
    for (first, second) in [
        ("0/property/recordGuid", "0/property/recordPath"),
        ("0/property/location", "0/property/variable"),
        ("0/values/0/location", "0/values/2/location"),
        ("0/values", "0/values/0/targetType"),
        (
            "1/values/0/sourcePointer/structIndex",
            "1/values/0/sourcePointer/instanceIndex",
        ),
    ] {
        assert_ne!(
            refs(first)?,
            refs(second)?,
            "{first} and {second} use different source fields"
        );
    }
    Ok(())
}

fn verify_roles(full: &Value, option: &Value) -> TestResult {
    let property = sets::property(sets::level(full, "handler")?, "Size")?;
    let variable = proof::uses(full, field_origin(property, "/variable")?)?
        .into_iter()
        .find(|used| used["role"] == "payload")
        .ok_or("declared variable payload")?;
    for (name, expected) in [
        ("variable", "payload"),
        ("status", "selector"),
        ("sourceError", "selector"),
    ] {
        let path = format!("/dependentProperties/0/property/{name}");
        let roles = proof::uses(full, field_origin(option, &path)?)?
            .into_iter()
            .filter(|used| used["location"] == variable["location"])
            .map(|used| &used["role"])
            .collect::<Vec<_>>();
        assert_eq!(roles, [expected], "original variable role for {name}");
    }
    let error = field_origin(option, "/dependentProperties/1/values/0/sourceError")?;
    assert!(
        proof::uses(full, error)?
            .iter()
            .any(|used| used["role"] == "conversion"),
        "the retained error text comes from conversion of the invalid pointer"
    );
    Ok(())
}

fn check_leaves(option: &Value, value: &Value, path: &str) -> TestResult {
    match value {
        Value::Object(fields) => {
            for (name, field) in fields {
                check_leaves(option, field, &format!("{path}/{name}"))?;
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                check_leaves(option, item, &format!("{path}/{index}"))?;
            }
        }
        _ => {
            let origin = field_origin(option, path)?;
            assert_eq!(origin["containsEncryptedSource"], true, "{path}");
            assert_eq!(origin["sourceSetComplete"], true, "{path}");
        }
    }
    Ok(())
}
