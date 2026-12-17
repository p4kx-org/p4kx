// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::{Value, json};

use super::{
    BASE, MISSING_ALIASES, READABLE_IMPLEMENTATION, TestResult, missing_ship, open_pair, publish,
    readable_entry, ships,
};

#[test]
fn vehicle_tags_distinguish_empty_missing_and_unavailable() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let folder = scratch.path();
    let xml = br#"<Vehicle itemPortTags="Family_A   Family_b Family_A" requiredItemTags="">
    <Parts><Part name="hull" class="Animated" mass="12" damageMax="8"/></Parts></Vehicle>"#;
    let archive = open_pair(folder, &missing_ship(), readable_entry(xml), &[])?;
    let document = publish(folder, &archive)?;
    let [missing, present] = ships(&document)? else {
        return Err("two physical vehicles".into());
    };
    for key in ["itemPortTags", "requiredItemTags"] {
        assert_eq!(
            missing[key],
            json!({
                "state": "unreadable", "value": null, "containsEncryptedSource": null,
                "missingSource": {"kind":"vehicleImplementation","paths":MISSING_ALIASES}
            })
        );
    }
    assert_eq!(
        present["itemPortTags"],
        tags(json!(["Family_A", "Family_b", "Family_A"]), false)
    );
    assert_eq!(present["requiredItemTags"], tags(json!([]), false));
    let schema = super::super::super::schema::basetool_catalog_schema();
    let validator = jsonschema::validator_for(&schema)?;
    let mut invalid = document;
    invalid["catalog"]["ships"][0]["itemPortTags"]["containsEncryptedSource"] = json!(false);
    assert!(!validator.is_valid(&invalid));
    invalid["catalog"]["ships"][0]["itemPortTags"]["containsEncryptedSource"] = Value::Null;
    invalid["catalog"]["ships"][0]["itemPortTags"]["state"] = json!("present");
    invalid["catalog"]["ships"][0]["itemPortTags"]["value"] = json!([]);
    assert!(!validator.is_valid(&invalid));
    invalid["catalog"]["ships"][0]["itemPortTags"]["state"] = json!("unreadable");
    invalid["catalog"]["ships"][0]["itemPortTags"]["value"] = Value::Null;
    let row = invalid["catalog"]["ships"][1]
        .as_object_mut()
        .ok_or("ship row")?;
    row.remove("itemPortTags");
    assert!(!validator.is_valid(&invalid));
    invalid["catalog"]["ships"][1]["itemPortTags"] = tags(json!("Family_A"), false);
    assert!(!validator.is_valid(&invalid));
    let legacy = invalid["catalog"]["ships"][1]
        .as_object_mut()
        .ok_or("ship row")?;
    legacy.remove("itemPortTags");
    legacy.remove("requiredItemTags");
    assert!(validator.is_valid(&invalid));
    invalid["catalog"]["ships"][1]["itemPortTags"] = tags(json!([]), true);
    assert!(!validator.is_valid(&invalid));
    Ok(())
}

#[test]
fn absent_vehicle_tags_retain_the_checked_document() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let archive = open_pair(scratch.path(), &missing_ship(), readable_entry(BASE), &[])?;
    let document = publish(scratch.path(), &archive)?;
    let ship = &ships(&document)?[1];
    for key in ["itemPortTags", "requiredItemTags"] {
        assert_eq!(
            ship[key],
            json!({"state":"absent","value":null,"containsEncryptedSource":false})
        );
    }
    Ok(())
}

#[test]
fn vehicle_tags_use_the_selected_modification_per_record() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let xml = br#"<Vehicle id="vehicle" itemPortTags="Base" requiredItemTags="Common">
    <Parts><Part name="hull" class="Animated" mass="12" damageMax="8"/></Parts>
    <Modifications><Modification name="Alternate">
      <Elems><Elem idRef="vehicle" name="itemPortTags" value="Alternate"/>
        <Elem idRef="vehicle" name="requiredItemTags" value="A B"/></Elems>
    </Modification></Modifications></Vehicle>"#;
    let variant = missing_ship().vehicle(READABLE_IMPLEMENTATION, "Alternate");
    let archive = open_pair(scratch.path(), &variant, readable_entry(xml), &[])?;
    let document = publish(scratch.path(), &archive)?;
    let [modified, base] = ships(&document)? else {
        return Err("two physical vehicles".into());
    };
    assert_eq!(modified["itemPortTags"], tags(json!(["Alternate"]), false));
    assert_eq!(modified["requiredItemTags"], tags(json!(["A", "B"]), false));
    assert_eq!(base["itemPortTags"], tags(json!(["Base"]), false));
    assert_eq!(base["requiredItemTags"], tags(json!(["Common"]), false));
    Ok(())
}

fn tags(value: Value, encrypted: bool) -> Value {
    let mut cell = json!({"state":"present", "containsEncryptedSource":encrypted});
    cell["value"] = value;
    cell
}
