// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::Kind;
use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_export::catalog_queries::starmap::StarmapDefinitionFamily;
use p4kx_extraction::DataForge;
use p4kx_testkit::{DataForgeBuilder, TestRecord, TestStruct, TestType, TestValue};
use serde_json::{Value, json};

use super::{Family, TestResult};

const TYPES: Family = Family {
    kind: Kind::StarmapTypes,
    source_type: "StarMapObjectType",
    selection: StarmapDefinitionFamily::Types,
};

#[test]
fn undeclared_and_declared_empty_starmap_families_require_distinct_availability() -> TestResult {
    for declared in [false, true] {
        let database = if declared {
            DataForgeBuilder::new().structure(TestStruct::new(TYPES.source_type))
        } else {
            DataForgeBuilder::new()
        };
        let bytes = database.build();
        let forge = DataForge::open(&bytes)?;
        let census = super::source_census(&forge, TYPES)?;
        assert_eq!(
            census.declared, declared,
            "source declaration is independent of owner count"
        );
        assert!(
            census.records.is_empty(),
            "the fixture has no physical owners"
        );
        let (expected, wrong) = if declared {
            (DatasetAvailability::Available, DatasetAvailability::Absent)
        } else {
            (DatasetAvailability::Absent, DatasetAvailability::Available)
        };
        super::verify_availability(census.declared, expected)?;
        assert!(
            super::verify_availability(census.declared, wrong).is_err(),
            "empty and absent cannot be exchanged"
        );
    }
    Ok(())
}

#[test]
fn original_starmap_membership_and_scalar_checks_reject_lost_rows_and_values() -> TestResult {
    let bytes = DataForgeBuilder::new()
        .structure(
            TestStruct::new(TYPES.source_type)
                .field("name", TestType::String)
                .field("spawnNavPoints", TestType::Bool)
                .field("showInMapSelectList", TestType::Bool)
                .field("validQuantumTravelDestination", TestType::Bool),
        )
        .record(
            TestRecord::new(1, TYPES.source_type, "FixtureType", "fixtures/type.xml")
                .value("name", TestValue::text("FixtureType")),
        )
        .build();
    let forge = DataForge::open(&bytes)?;
    let census = super::source_census(&forge, TYPES)?;
    let record = forge.record(0).ok_or("synthetic starmap owner")?;
    let mut row = json!({
        "recordIndex": cell(&json!(0)), "guid": cell(&json!(record.guid().to_string())),
        "recordPath": cell(&json!(record.record_path()?)), "sourceType": cell(&json!(TYPES.source_type)),
        "name": cell(&json!("FixtureType")), "spawnNavPoints": cell(&json!(false)),
        "showInMapSelectList": cell(&json!(false)), "validQuantumTravelDestination": cell(&json!(false))
    });
    let count = super::verify_rows(&forge, TYPES, &census, std::slice::from_ref(&row))?;
    assert_eq!(
        count.rows, 1,
        "the original fixture row passes the installed comparator"
    );
    assert!(
        super::verify_rows::<Value>(&forge, TYPES, &census, &[]).is_err(),
        "dropping an original owner is detected"
    );
    let name = row
        .get_mut("name")
        .and_then(Value::as_object_mut)
        .ok_or("fixture name carrier")?;
    name.insert("value".to_owned(), json!("Changed"));
    assert!(
        super::verify_rows(&forge, TYPES, &census, &[row]).is_err(),
        "changing an original scalar is detected"
    );
    Ok(())
}

fn cell(value: &Value) -> Value {
    json!({"state": "present", "value": value, "containsEncryptedSource": null})
}
