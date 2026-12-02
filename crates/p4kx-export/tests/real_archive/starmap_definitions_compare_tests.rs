// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::Kind;
use p4kx_extraction::{DataForge, TreeBuilder, Value as Original, ValueError};
use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};
use serde_json::{Map, Value, json};

use super::TestResult;

const OBJECT: &str = "StarMapObject";
const TRAVEL: &str = "StarMapQuantumTravelDataParams";
const RADII: [(&str, f32); 5] = [
    ("obstructionRadius", 7.0),
    ("arrivalRadius", 3.0),
    ("adoptionRadius", -0.0),
    ("arrivalPointDetectionOffset", f32::INFINITY),
    ("subPointRadiusMultiplier", 0.25),
];

#[test]
fn object_size_and_travel_oracle_rejects_changed_bits_and_finite_values() -> TestResult {
    let bytes = database();
    let forge = DataForge::open(&bytes)?;
    let record = forge.record(0).ok_or("original synthetic starmap object")?;
    let mut builder = TreeBuilder::new();
    let tree = builder.build(&record)?;
    let row = object();
    super::body(Kind::StarmapObjects, &tree, &row)?;
    let fields = [
        "size",
        "minimumDisplaySize",
        "quantumTravelData/value/obstructionRadius",
        "quantumTravelData/value/arrivalRadius",
        "quantumTravelData/value/adoptionRadius",
        "quantumTravelData/value/arrivalPointDetectionOffset",
        "quantumTravelData/value/subPointRadiusMultiplier",
    ];
    for field in fields {
        let changed_bits = if field == "size" {
            "3ff0000000000000"
        } else {
            "3f800000"
        };
        for (member, replacement) in [("rawBits", json!(changed_bits)), ("finite", json!(1.0))] {
            let mut changed = row.clone();
            let address = format!("/{field}/value/{member}");
            *changed
                .pointer_mut(&address)
                .ok_or("original numeric fixture cell")? = replacement;
            assert!(
                super::body(Kind::StarmapObjects, &tree, &changed).is_err(),
                "the original object rejects changed {address} without relying on row counts",
            );
        }
    }
    Ok(())
}

#[test]
fn travel_oracle_distinguishes_absent_null_unreadable_and_invalid_sources() -> TestResult {
    let error = ValueError::InvalidPointer {
        struct_index: u32::MAX,
        instance_index: u32::MAX,
    };
    for (source, expected) in [
        (None, "absent"),
        (Some(Original::Null), "null"),
        (Some(Original::Error(error)), "unreadable"),
        (Some(Original::Bool(false)), "invalid"),
    ] {
        super::verify_quantum_travel(source.as_ref(), &state(expected))?;
        let wrong = if expected == "absent" {
            "null"
        } else {
            "absent"
        };
        assert!(
            super::verify_quantum_travel(source.as_ref(), &state(wrong)).is_err(),
            "the original {expected} state is not interchangeable with {wrong}",
        );
        assert!(
            super::verify_quantum_travel(source.as_ref(), &present(&json!({}))).is_err(),
            "an original {expected} pointer cannot produce a present navigation block",
        );
    }
    Ok(())
}

fn database() -> Vec<u8> {
    let mut travel = TestStruct::new(TRAVEL);
    let mut values = TestInstance::new(TRAVEL);
    for (field, value) in RADII {
        travel = travel.field(field, TestType::Single);
        values = values.value(field, TestValue::Single(value));
    }
    DataForgeBuilder::new()
        .version(8)
        .structure(travel)
        .structure(
            TestStruct::new(OBJECT)
                .field("size", TestType::Double)
                .field("minimumDisplaySize", TestType::Single)
                .field(
                    "quantumTravelData",
                    TestType::StrongPointer(TRAVEL.to_owned()),
                ),
        )
        .record(
            TestRecord::new(
                1,
                OBJECT,
                "StarMapObject.Fixture",
                "libs/foundry/records/starmap/pu/fixture.xml",
            )
            .value("size", TestValue::Double(4.0))
            .value("minimumDisplaySize", TestValue::Single(-0.0))
            .value("quantumTravelData", TestValue::Struct(values)),
        )
        .build()
}

fn object() -> Value {
    let mut travel = Map::new();
    for (field, value) in RADII {
        travel.insert(
            field.to_owned(),
            present(&json!({
                "rawBits": format!("{:08x}", value.to_bits()),
                "finite": value.is_finite().then_some(value),
            })),
        );
    }
    let mut row = json!({
        "size": present(&json!({"rawBits": "4010000000000000", "finite": 4.0})),
        "minimumDisplaySize": present(&json!({"rawBits": "80000000", "finite": -0.0})),
        "quantumTravelData": present(&Value::Object(travel)),
    });
    for field in [
        "hideInStarmap",
        "hideInWorld",
        "blockTravel",
        "isScannable",
        "noAutoBodyRecovery",
        "type",
        "parent",
        "jurisdiction",
        "affiliation",
        "locationHierarchyTag",
        "amenities",
    ] {
        row[field] = state("absent");
    }
    row
}

fn present(value: &Value) -> Value {
    json!({"state": "present", "value": value, "containsEncryptedSource": false})
}

fn state(value: &str) -> Value {
    json!({"state": value, "value": null, "containsEncryptedSource": false})
}
