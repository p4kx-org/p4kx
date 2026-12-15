// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::{Value, json};

use super::basetool_catalog_schema;
use super::tests::fixture;

fn contract_origins() -> Value {
    [
        "/debugName",
        "/handler",
        "/handlerNotForRelease",
        "/handlerWorkInProgress",
        "/notForRelease",
        "/workInProgress",
        "/templateGuid",
        "/minStandingGuid",
        "/maxStandingGuid",
        "/standingRequirements",
    ]
    .into_iter()
    .map(|path| (path.to_owned(), json!({"containsEncryptedSource": false})))
    .collect()
}

#[test]
fn requires_reduced_contract_markers_and_excludes_proof_references()
-> Result<(), Box<dyn std::error::Error>> {
    let validator = jsonschema::validator_for(&basetool_catalog_schema())?;
    let mut document = fixture()?;
    let path = "/catalog/projections/contracts/rows";
    let mut check = |row: Value, valid: bool| -> Result<(), Box<dyn std::error::Error>> {
        *document.pointer_mut(path).ok_or("contract rows")? = json!([row]);
        assert_eq!(validator.is_valid(&document), valid, "{row}");
        Ok(())
    };
    let mut origins = contract_origins();
    origins["/standingRequirements/0/level"] = json!({"containsEncryptedSource": null});
    check(json!({"fieldOrigins": origins}), true)?;
    check(json!({}), false)?;
    check(json!({"fieldOrigins": {}}), false)?;
    for (path, marker) in [
        ("/debugName", json!({})),
        ("/debugName", json!({"containsEncryptedSource": "false"})),
        (
            "/debugName",
            json!({"containsEncryptedSource": true, "sourceUsesRefs": []}),
        ),
        (
            "/source/handlerIndex",
            json!({"containsEncryptedSource": false}),
        ),
        (
            "/standingRequirements/01/level",
            json!({"containsEncryptedSource": true}),
        ),
        (
            "/standingRequirements/0/missing",
            json!({"containsEncryptedSource": null}),
        ),
    ] {
        let mut invalid = origins.clone();
        invalid[path] = marker;
        check(json!({"fieldOrigins": invalid}), false)?;
    }
    Ok(())
}

fn diagnosed_row(projected: bool) -> Value {
    let key = json!({"state": "unreadable", "value": null, "containsEncryptedSource": null});
    let mut row = json!({
        "title": if projected { json!({"key": key, "translations": {}}) } else { key },
        "titleDiagnostic": {
            "kind": "verifiedMissingTemplateTarget",
            "targetGuid": {
                "state": "present",
                "value": "11111111-1111-1111-1111-111111111111",
                "containsEncryptedSource": true
            }
        }
    });
    if !projected {
        row["fieldOrigins"] = contract_origins();
    }
    row
}

#[test]
fn limits_title_diagnostics_to_unreadable_keys() -> Result<(), Box<dyn std::error::Error>> {
    let schema = basetool_catalog_schema();
    let validator = jsonschema::validator_for(&schema)?;
    let mut document = fixture()?;
    for (table, projected) in [("missionTitles", true), ("contracts", false)] {
        let rows_path = format!("/catalog/projections/{table}/rows");
        let mut row = diagnosed_row(projected);
        *document.pointer_mut(&rows_path).ok_or("fixture rows")? = json!([row]);
        assert!(validator.is_valid(&document), "{table}");
        let diagnostic = row
            .as_object_mut()
            .ok_or("fixture row")?
            .remove("titleDiagnostic")
            .ok_or("fixture diagnostic")?;
        *document.pointer_mut(&rows_path).ok_or("fixture rows")? = json!([row]);
        assert!(
            !validator.is_valid(&document),
            "unexplained title in {table}"
        );
        row["titleDiagnostic"] = diagnostic;
        let key_path = if projected { "/title/key" } else { "/title" };
        for (path, invalid) in [
            ("/titleDiagnostic/kind".to_owned(), json!("unreadable")),
            (
                "/titleDiagnostic/targetGuid/state".to_owned(),
                json!("absent"),
            ),
            (
                "/titleDiagnostic/targetGuid/value".to_owned(),
                json!("invalid guid"),
            ),
            (format!("{key_path}/value"), json!("not null")),
            (format!("{key_path}/state"), json!("absent")),
            (format!("{key_path}/containsEncryptedSource"), json!(false)),
        ] {
            let mut invalid_row = row.clone();
            *invalid_row.pointer_mut(&path).ok_or("fixture member")? = invalid;
            *document.pointer_mut(&rows_path).ok_or("fixture rows")? = json!([invalid_row]);
            assert!(!validator.is_valid(&document), "{table}: {path}");
        }
        if projected {
            row["title"]["translations"] = json!({"en": null});
            *document.pointer_mut(&rows_path).ok_or("fixture rows")? = json!([row]);
            assert!(!validator.is_valid(&document), "translation without title");
        }
        *document.pointer_mut(&rows_path).ok_or("fixture rows")? = Value::Array(Vec::new());
    }
    Ok(())
}

#[test]
fn requires_template_diagnostics_for_unreadable_contract_value_and_layer_pairs()
-> Result<(), Box<dyn std::error::Error>> {
    let schema = basetool_catalog_schema();
    let validator = jsonschema::validator_for(&schema)?;
    let mut document = fixture()?;
    let path = "/catalog/projections/contracts/rows";
    let cell = json!({"state": "unreadable", "value": null, "containsEncryptedSource": null});
    let diagnostic = json!({
        "kind": "verifiedMissingTemplateTarget",
        "targetGuid": {
            "state": "present", "value": "11111111-1111-1111-1111-111111111111",
            "containsEncryptedSource": false
        }
    });
    let choice = json!({"value": cell, "layer": cell, "diagnostic": diagnostic});
    let row = json!({
        "fieldOrigins": contract_origins(),
        "title": cell, "titleDiagnostic": diagnostic, "canBeShared": choice, "illegal": choice
    });
    *document.pointer_mut(path).ok_or("fixture rows")? = json!([row]);
    assert!(validator.is_valid(&document));

    for (owner, member) in [
        ("", "titleDiagnostic"),
        ("/canBeShared", "diagnostic"),
        ("/canBeShared", "value"),
        ("/illegal", "layer"),
        ("/illegal/diagnostic", "targetGuid"),
    ] {
        let mut invalid = row.clone();
        invalid
            .pointer_mut(owner)
            .and_then(Value::as_object_mut)
            .ok_or("fixture member")?
            .remove(member)
            .ok_or("removable fixture field")?;
        *document.pointer_mut(path).ok_or("fixture rows")? = json!([invalid]);
        assert!(!validator.is_valid(&document), "{owner}/{member}");
    }
    let mut invalid = row;
    *invalid
        .pointer_mut("/illegal/layer/containsEncryptedSource")
        .ok_or("layer marker")? = json!(false);
    *document.pointer_mut(path).ok_or("fixture rows")? = json!([invalid]);
    assert!(
        !validator.is_valid(&document),
        "unreadable layer with false marker"
    );
    Ok(())
}

#[test]
fn template_diagnostics_cover_each_affected_default_with_a_present_title()
-> Result<(), Box<dyn std::error::Error>> {
    let validator = jsonschema::validator_for(&basetool_catalog_schema())?;
    let mut document = fixture()?;
    let path = "/catalog/projections/contracts/rows";
    let mut check = |row: &Value, valid: bool| -> Result<(), Box<dyn std::error::Error>> {
        *document.pointer_mut(path).ok_or("contract rows")? = json!([row]);
        assert_eq!(validator.is_valid(&document), valid, "{row}");
        Ok(())
    };
    let diagnosed = diagnosed_row(false);
    let cell = &diagnosed["title"];
    let diagnostic = &diagnosed["titleDiagnostic"];
    let choice = json!({"value": cell, "layer": cell, "diagnostic": diagnostic});
    let row = json!({
        "fieldOrigins": contract_origins(), "templateGuid": null, "canBeShared": choice,
        "title": {"state": "present", "value": "fixture_title", "containsEncryptedSource": true}
    });
    check(&row, true)?;
    let mut both = row.clone();
    both["illegal"] = choice;
    check(&both, true)?;
    both.as_object_mut().ok_or("row")?.remove("canBeShared");
    check(&both, true)?;
    for (field, invalid) in [
        ("titleDiagnostic", diagnostic.clone()),
        ("title", Value::Null),
        ("templateGuid", diagnostic["targetGuid"]["value"].clone()),
    ] {
        let mut bad = row.clone();
        bad[field] = invalid;
        check(&bad, false)?;
    }
    for (pointer, invalid) in [
        ("/title/state", json!("absent")),
        ("/title/value", Value::Null),
        ("/canBeShared/diagnostic/targetGuid/value", json!("invalid")),
        ("/canBeShared/layer/containsEncryptedSource", json!(false)),
        ("/canBeShared/value/state", json!("present")),
    ] {
        let mut bad = row.clone();
        *bad.pointer_mut(pointer).ok_or("fixture member")? = invalid;
        check(&bad, false)?;
    }
    Ok(())
}
