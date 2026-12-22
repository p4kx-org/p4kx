// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use serde_json::{Value, json};

use super::super::plan;
use super::super::selected_tables::{Selection, is_staged_dataset};
use super::basetool_catalog_schema;
use crate::contract::SCHEMA_VERSION;
use crate::ship_store_pledge::ship_store_pledges;

#[path = "schema_cargo_occupancy_tests.rs"]
mod cargo_occupancy_tests;
#[path = "schema_jump_tests.rs"]
mod jump_tests;
#[path = "schema_scope_tests.rs"]
mod scope_tests;
#[path = "schema_shop_tests.rs"]
mod shop_tests;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

#[test]
fn accepts_the_reduced_envelope_and_typed_localization() -> TestResult {
    let schema = basetool_catalog_schema();
    let validator = jsonschema::validator_for(&schema)?;
    let document = fixture()?;
    assert!(
        validator.is_valid(&document),
        "the reduced document satisfies its structural schema"
    );
    assert_eq!(
        schema.pointer("/properties/catalog/properties/texts/properties/gameTexts/items/properties/id/properties/value/x-gameText"),
        Some(&json!(true)),
        "the protected text identifier keeps its schema classification"
    );
    Ok(())
}

#[test]
fn validates_compact_mount_counts_without_a_full_occurrence_list() -> TestResult {
    let mut document = fixture()?;
    let validator = jsonschema::validator_for(&basetool_catalog_schema())?;
    let initial =
        serde_json::to_value(crate::default_mount_editability::DefaultMountEditability::default())?;
    document["catalog"]["items"] = json!([{"defaultMountEditability": present(&initial)}]);
    assert!(validator.is_valid(&document));
    let counts = &mut document["catalog"]["items"][0]["defaultMountEditability"]["value"];
    counts["mounts"] = json!([]);
    assert!(
        !validator.is_valid(&document),
        "full occurrences are outside the compact shape"
    );
    document["catalog"]["items"][0]["defaultMountEditability"]["value"] = initial;
    document["catalog"]["items"][0]["defaultMountEditability"]["value"]["editable"] = json!(-1);
    assert!(!validator.is_valid(&document), "counts are unsigned");
    Ok(())
}

#[test]
fn rejects_wrong_profile_metadata_scope_and_unavailable_tables() -> TestResult {
    let schema = basetool_catalog_schema();
    let validator = jsonschema::validator_for(&schema)?;
    let document = fixture()?;
    let loadouts_path = coverage_field("loadouts", "selection")?;
    for (pointer, invalid) in [
        ("/format", json!("p4kx-catalog-markers")),
        ("/formatVersion", json!(2)),
        ("/catalog/schemaVersion", json!(2)),
        ("/catalog/source/build/changeNumber", json!(123)),
        ("/catalog/exportHealth/status", json!("partial")),
        ("/catalog/exportHealth/scope", json!(["items"])),
        ("/catalog/configurations", json!({})),
        ("/catalog/projections/jumpConnections", table("unavailable")),
        (
            "/catalog/projections/jumpConnections",
            json!({"availability":"absent","rows":[{}]}),
        ),
        ("/catalog/shops", json!({})),
        (
            "/catalog/texts/publicNames/0/translations/value",
            json!({"fr":forms("Absent locale")}),
        ),
        (
            "/catalog/texts/publicNames/0/translations/value/en/sourceText/value",
            Value::Null,
        ),
        (&loadouts_path, json!("shipAndVehicleRoots")),
    ] {
        let mut malformed = document.clone();
        *malformed
            .pointer_mut(pointer)
            .ok_or("fixture schema mutation path")? = invalid;
        assert!(
            !validator.is_valid(&malformed),
            "the reduced schema must reject an invalid {pointer}"
        );
    }
    let mut malformed = document;
    let Some(catalog) = malformed.get_mut("catalog").and_then(Value::as_object_mut) else {
        return Err("fixture catalog object".into());
    };
    catalog.insert("provenance".to_owned(), json!({}));
    assert!(
        !validator.is_valid(&malformed),
        "a generic provenance member cannot enter this publication profile"
    );
    Ok(())
}

#[test]
fn validates_optional_missing_vehicle_source_diagnostics() -> TestResult {
    let schema = basetool_catalog_schema();
    let validator = jsonschema::validator_for(&schema)?;
    let mut document = fixture()?;
    let ships = document
        .pointer_mut("/catalog/ships")
        .ok_or("fixture ships")?;
    *ships = json!([{"mass": {
        "state": "unreadable", "value": null, "containsEncryptedSource": null,
        "missingSource": {"kind": "vehicleImplementation", "paths": ["Vehicles/fixture.xml"]}
    }}]);
    assert!(
        validator.is_valid(&document),
        "the diagnostic is an optional cell member"
    );
    for invalid in [
        json!({"kind": "vehicleImplementation", "paths": []}),
        json!({"kind": "unreadable", "paths": ["Vehicles/fixture.xml"]}),
        json!({"kind": "vehiclePatch", "paths": ["Vehicles/fixture.xml"], "unsupported": true}),
    ] {
        *document
            .pointer_mut("/catalog/ships/0/mass/missingSource")
            .ok_or("fixture vehicle diagnostic")? = invalid;
        assert!(
            !validator.is_valid(&document),
            "the diagnostic has a known source and paths"
        );
    }
    Ok(())
}

#[test]
fn loadout_ports_validate_physical_targets_at_every_depth() -> TestResult {
    let validator = jsonschema::validator_for(&basetool_catalog_schema())?;
    let mut document = fixture()?;
    let nested = json!({
        "itemRecordIndex": {"state": "present", "value": 0, "containsEncryptedSource": null}
    });
    *document
        .pointer_mut("/catalog/loadouts")
        .ok_or("fixture loadouts")? = json!([{"ports": [{"ports": [nested]}]}]);
    assert!(validator.is_valid(&document));
    for invalid in [Value::Null, json!(-1), json!(u64::from(u32::MAX) + 1)] {
        *document
            .pointer_mut("/catalog/loadouts/0/ports/0/ports/0/itemRecordIndex/value")
            .ok_or("nested target")? = invalid;
        assert!(!validator.is_valid(&document));
    }
    Ok(())
}

#[test]
fn nested_mount_flags_and_visibility_are_additive_typed_cells() -> TestResult {
    let validator = jsonschema::validator_for(&basetool_catalog_schema())?;
    let mut document = fixture()?;
    let mount = present(&json!({
        "editability": "conflicting", "swapOnly": true, "unknownWords": []
    }));
    document["catalog"]["loadouts"] = json!([{"ports": [{"ports": [{
        "mountFlags": mount, "visibility": present(&json!("visible"))
    }]}]}]);
    assert!(
        validator.is_valid(&document),
        "mixed old and extended ports"
    );
    for (field, invalid) in [
        ("mountFlags/value/editability", json!("fixed")),
        ("mountFlags/value/swapOnly", json!(1)),
        ("mountFlags/value/unknownWords", json!([{"word":"other"}])),
        ("mountFlags/state", json!("absent")),
        ("visibility/value", json!(false)),
    ] {
        let mut malformed = document.clone();
        let path = format!("/catalog/loadouts/0/ports/0/ports/0/{field}");
        *malformed.pointer_mut(&path).ok_or("nested port field")? = invalid;
        assert!(!validator.is_valid(&malformed), "{field}");
    }
    Ok(())
}

#[test]
fn validates_the_optional_loadout_port_inventory_diagnostic() -> TestResult {
    let validator = jsonschema::validator_for(&basetool_catalog_schema())?;
    let mut document = fixture()?;
    let loadouts = document
        .pointer_mut("/catalog/loadouts")
        .ok_or("fixture loadouts")?;
    *loadouts = json!([
        {"ports": []},
        {"ports": [], "portInventoryMissingSource": {
            "kind": "vehiclePatch", "paths": ["Vehicles/fixture.xml"]
        }}
    ]);
    assert!(validator.is_valid(&document));
    for invalid in [Value::Null, json!({"kind": "vehiclePatch", "paths": []})] {
        *document
            .pointer_mut("/catalog/loadouts/1/portInventoryMissingSource")
            .ok_or("fixture port inventory diagnostic")? = invalid;
        assert!(!validator.is_valid(&document));
    }
    Ok(())
}

#[test]
fn accepts_blueprint_rows_with_a_verified_missing_product() -> TestResult {
    let validator = jsonschema::validator_for(&basetool_catalog_schema())?;
    let mut document = fixture()?;
    *document
        .pointer_mut("/catalog/projections/blueprintPresentation/rows")
        .ok_or("fixture Blueprint presentations")? = json!([
        {},
        {"producedItem": {"name": "existing shape"}},
        missing_product(None),
        missing_product(Some(true))
    ]);
    assert!(
        validator.is_valid(&document),
        "ordinary and diagnosed rows can coexist"
    );
    Ok(())
}

#[test]
fn requires_a_valid_missing_product_diagnostic_for_an_unreadable_product() -> TestResult {
    let validator = jsonschema::validator_for(&basetool_catalog_schema())?;
    let mut document = fixture()?;
    let rows = "/catalog/projections/blueprintPresentation/rows";
    for (path, value) in [
        ("/diagnostic", Value::Null),
        ("/diagnostic/kind", json!("unreadable")),
        ("/diagnostic/targetGuid/state", json!("absent")),
        ("/diagnostic/targetGuid/value", json!("invalid guid")),
        ("/diagnostic/targetGuid/containsEncryptedSource", json!(0)),
        ("/producedItem/state", json!("absent")),
        ("/producedItem/value", json!("unexpected value")),
        ("/producedItem/containsEncryptedSource", json!("true")),
        ("/producedItem/containsEncryptedSource", json!(true)),
        ("/dismantle/state", json!("unreadable")),
        ("/dismantle/value", json!({})),
        ("/dismantle/containsEncryptedSource", json!([])),
        ("/dismantle/containsEncryptedSource", json!(false)),
    ] {
        let mut row = missing_product(None);
        *row.pointer_mut(path)
            .ok_or("fixture missing product field")? = value;
        *document.pointer_mut(rows).ok_or("fixture rows")? = json!([row]);
        assert!(!validator.is_valid(&document), "invalid field {path}");
    }
    for (path, key) in [
        ("", "diagnostic"),
        ("", "producedItem"),
        ("", "dismantle"),
        ("/diagnostic", "targetGuid"),
        ("/diagnostic/targetGuid", "containsEncryptedSource"),
        ("/producedItem", "containsEncryptedSource"),
        ("/dismantle", "containsEncryptedSource"),
    ] {
        let mut row = missing_product(None);
        row.pointer_mut(path)
            .and_then(Value::as_object_mut)
            .ok_or("fixture missing product object")?
            .remove(key)
            .ok_or("fixture missing product field")?;
        *document.pointer_mut(rows).ok_or("fixture rows")? = json!([row]);
        assert!(
            !validator.is_valid(&document),
            "required field {path}/{key}"
        );
    }
    Ok(())
}

fn missing_product(target_encryption: Option<bool>) -> Value {
    json!({
        "producedItem": {"state": "unreadable", "value": null, "containsEncryptedSource": null},
        "dismantle": {"state": "absent", "value": null, "containsEncryptedSource": null},
        "diagnostic": {
            "kind": "verifiedMissingProducedItemTarget",
            "targetGuid": {
                "state": "present", "value": "50e8a9f6-f956-4000-8ace-7c0ca9a91f5d",
                "containsEncryptedSource": target_encryption
            }
        }
    })
}

fn coverage_field(path: &str, field: &str) -> TestResult<String> {
    let position = plan::SELECTION
        .into_iter()
        .filter(|path| is_staged_dataset(path))
        .position(|selected| selected == path)
        .ok_or("dataset coverage position")?;
    Ok(format!("/catalog/completeness/{position}/{field}"))
}

pub(super) fn fixture() -> TestResult<Value> {
    let mut catalog = fixture_metadata()?;
    let content = catalog.as_object_mut().ok_or("fixture catalog members")?;
    let mut coverage = Vec::new();
    for path in plan::SELECTION
        .into_iter()
        .filter(|path| is_staged_dataset(path))
    {
        if let Some((section, dataset)) = path.split_once('.') {
            let section = content.entry(section).or_insert_with(|| json!({}));
            let items = section.as_object_mut().ok_or("fixture catalog section")?;
            let availability = if path == super::CONNECTIONS {
                "absent"
            } else {
                "available"
            };
            items.insert(dataset.to_owned(), table(availability));
        } else {
            content.insert(path.to_owned(), json!([]));
        }
        coverage.push(json!({"path": path, "rows": 0, "selection": Selection::for_path(path)}));
    }
    content.insert("completeness".to_owned(), json!(coverage));
    Ok(json!({"format": plan::FORMAT, "formatVersion": plan::FORMAT_VERSION, "catalog": catalog}))
}

fn fixture_metadata() -> TestResult<Value> {
    Ok(json!({
        "schemaVersion": SCHEMA_VERSION,
        "source": {
            "channel": "LIVE",
            "build": {
                "branch": "sc-alpha-5.0",
                "version": "5.0.0",
                "changeNumber": "123",
                "buildId": "fixture",
                "publicPatch": null,
            },
            "archiveSize": 1,
            "archiveModified": null,
            "archiveKey": "given",
            "encryptedEntriesUnread": 0,
            "toolVersion": "0.5.0",
            "exportedAt": "2026-11-27T00:00:00Z",
        },
        "exportHealth": {"status": "complete", "scope": plan::SELECTION.as_slice()},
        "shipStorePledges": ship_store_pledges()?,
        "texts": {
            "publicNames": [{
                "id": present(&json!("name:8:@fixture")),
                "key": present(&json!("@fixture")),
                "translations": present(&json!({"en": forms("Name"), "de": forms("Bezeichnung")})),
            }],
            "gameTexts": [{
                "id": present(&json!("text:8:@fixture")),
                "key": present(&json!("@fixture")),
                "translations": present(&json!({
                    "en": {
                        "sourceText":{"state":"absent","value": null,"containsEncryptedSource":null},
                        "displayText":{"state":"absent","value": null,"containsEncryptedSource":null}
                    }
                })),
            }],
        },
    }))
}

fn table(availability: &str) -> Value {
    json!({"availability": availability, "rows": []})
}

fn forms(text: &str) -> Value {
    json!({"sourceText": present(&json!(text)), "displayText": present(&json!(text))})
}

fn present(value: &Value) -> Value {
    json!({"state": "present", "value": value, "containsEncryptedSource": true})
}
