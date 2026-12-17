// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::{Value, json};

use super::TestResult;

#[test]
fn attachment_occupancy_is_an_optional_pair_of_sourced_measurements() -> TestResult {
    let mut document = super::fixture()?;
    let validator = jsonschema::validator_for(&super::basetool_catalog_schema())?;
    let number = |finite: f32| super::present(&json!({"type": "f32", "finite": finite}));
    let volume = super::present(&json!({
        "kind": "standardCargoUnit",
        "sourceType": super::present(&json!("SStandardCargoUnit")),
        "standardCargoUnits": number(32.0)
    }));
    let dimensions =
        super::present(&json!({"x": number(2.5), "y": number(10.0), "z": number(2.5)}));
    let mut validate = |attachment: &Value| {
        let component = json!({"kind": "attachment", "value": super::present(attachment)});
        document["catalog"]["definitions"]["items"] = json!({
            "availability": "available",
            "rows": [{"components": super::present(&json!([component]))}]
        });
        validator.is_valid(&document)
    };
    let mut cargo = json!({"itemType": super::present(&json!("Cargo"))});
    assert!(validate(&cargo), "legacy cargo attachment");
    cargo["inventoryOccupancyVolume"] = volume;
    assert!(!validate(&cargo), "missing dimensions");
    cargo["inventoryOccupancyDimensions"] = dimensions;
    assert!(validate(&cargo), "complete cargo attachment");
    for (path, value) in [
        (
            "/inventoryOccupancyVolume/value/standardCargoUnits",
            json!(32),
        ),
        (
            "/inventoryOccupancyVolume/value/sourceType/value",
            json!("SMicroCargoUnit"),
        ),
        (
            "/inventoryOccupancyVolume/value/kind",
            json!("microCargoUnit"),
        ),
        (
            "/inventoryOccupancyDimensions/value/y/value/type",
            json!("f64"),
        ),
        (
            "/inventoryOccupancyDimensions/value/x/containsEncryptedSource",
            json!(1),
        ),
    ] {
        let mut malformed = cargo.clone();
        *malformed.pointer_mut(path).ok_or("cargo measurement")? = value;
        assert!(!validate(&malformed), "accepted malformed field {path}");
    }
    cargo
        .as_object_mut()
        .ok_or("attachment")?
        .remove("inventoryOccupancyVolume");
    assert!(!validate(&cargo), "missing volume");
    Ok(())
}
