// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use jsonschema::Validator;
use serde_json::{Value, json};

use super::TestResult;

fn resolution(status: &str) -> Value {
    json!({
        "shopKey": super::present(&json!("shop")),
        "status": super::present(&json!(status))
    })
}

fn accepts(validator: &Validator, document: &mut Value, row: Value) -> bool {
    document["catalog"]["declarations"]["shopInventoryResolution"]["rows"] =
        Value::Array(vec![row]);
    validator.is_valid(document)
}

#[test]
fn requires_the_shop_diagnostic_only_for_unscanned_resolutions() -> TestResult {
    let validator = jsonschema::validator_for(&super::basetool_catalog_schema())?;
    let mut document = super::fixture()?;
    for status in [
        "resolved",
        "placeholder",
        "ambiguous",
        "missing",
        "emptySource",
        "noDeclaredFile",
        "unscanned",
    ] {
        let required = status == "unscanned";
        assert_eq!(
            accepts(&validator, &mut document, resolution(status)),
            !required,
            "{status} alone"
        );
        let mut row = resolution(status);
        row["diagnostic"] = json!("noObservedDeclaration");
        assert_eq!(
            accepts(&validator, &mut document, row),
            required,
            "{status} diagnosed"
        );
    }
    Ok(())
}

#[test]
fn resolution_markers_include_the_shop_key_and_preserve_uncertainty() -> TestResult {
    let validator = jsonschema::validator_for(&super::basetool_catalog_schema())?;
    let mut document = super::fixture()?;
    let encrypted = Some(true);
    let plain = Some(false);
    for (key, resolved, unscanned) in [
        (encrypted, &[encrypted][..], encrypted),
        (plain, &[None, plain, encrypted][..], None),
        (None, &[None, encrypted][..], None),
    ] {
        for marker in [None, plain, encrypted] {
            for (status, valid) in [
                ("resolved", resolved.contains(&marker)),
                ("unscanned", marker == unscanned),
            ] {
                let mut row = resolution(status);
                if status == "unscanned" {
                    row["diagnostic"] = json!("noObservedDeclaration");
                }
                row["shopKey"]["containsEncryptedSource"] = json!(key);
                row["status"]["containsEncryptedSource"] = json!(marker);
                assert_eq!(
                    accepts(&validator, &mut document, row),
                    valid,
                    "{status} with key {key:?} and status marker {marker:?}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn rejects_invalid_shop_diagnostics_and_unpublishable_resolution_cells() -> TestResult {
    let validator = jsonschema::validator_for(&super::basetool_catalog_schema())?;
    let mut document = super::fixture()?;
    let mut diagnosed = resolution("unscanned");
    diagnosed["diagnostic"] = json!("noObservedDeclaration");
    assert!(
        accepts(&validator, &mut document, diagnosed.clone()),
        "the unmodified diagnostic must satisfy the schema"
    );
    for (pointer, invalid) in [
        ("/diagnostic", Value::Null),
        ("/diagnostic", json!("emptySource")),
        ("/shopKey/state", json!("absent")),
        ("/shopKey/value", Value::Null),
        ("/status/state", json!("unreadable")),
        ("/status/containsEncryptedSource", json!("true")),
    ] {
        let mut row = diagnosed.clone();
        *row.pointer_mut(pointer).ok_or("fixture resolution field")? = invalid;
        assert!(
            !accepts(&validator, &mut document, row),
            "invalid {pointer}"
        );
    }
    for row in [
        resolution("unreadable"),
        resolution("unknown"),
        json!({"shopKey": super::present(&json!("shop"))}),
        json!({"status": super::present(&json!("resolved"))}),
    ] {
        assert!(
            !accepts(&validator, &mut document, row),
            "each resolution requires a Shop key and a publishable status"
        );
    }
    Ok(())
}
