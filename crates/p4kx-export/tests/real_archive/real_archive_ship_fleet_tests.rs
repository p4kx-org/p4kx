// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde::de::DeserializeSeed as _;
use serde_json::{Value, json};

use super::ship_markers::Issues;
use super::{Owner, ShipRows, TestResult, fingerprint, verify_counts};

fn full(index: u32) -> Value {
    json!({
        "index": index,
        "cell": {"state":"present", "value":7, "sourceSetComplete":true,
                 "sourceUsesRefs":["origin"], "containsEncryptedSource":true},
        "variantOf":{"state":"absent", "value":null, "sourceSetComplete":true,
                     "sourceUseSetRef":7, "sourceUsesRefs":[], "failedSourceUseRefs":[],
                     "containsEncryptedSource":true}
    })
}

fn owner(index: u32) -> TestResult<Owner> {
    let expected = json!({
        "index": index,
        "cell":{"state":"present","value":7,"containsEncryptedSource":true},
        "variantOf":{"state":"absent","value":null,"containsEncryptedSource":true}
    });
    Ok(Owner {
        index,
        guid: "00112233-4455-6677-8899-aabbccddeeff"
            .parse()
            .map_err(|_| "fixture GUID")?,
        path: String::new(),
        issues: Issues {
            owner: false,
            dependency: false,
        },
        digest: fingerprint(expected)?,
    })
}

#[test]
fn retains_order_multiplicity_and_shared_markers() -> TestResult {
    let expected = [owner(1)?, owner(2)?];
    let rows = ShipRows(&expected);
    assert_eq!(
        rows.deserialize(json!([full(1), full(2)]))?,
        2,
        "ordered row count"
    );
    for invalid in [
        json!([full(2), full(1)]),
        json!([full(1)]),
        json!([full(1), full(1)]),
        json!([full(1), full(2), full(2)]),
    ] {
        assert!(
            rows.deserialize(invalid).is_err(),
            "order and multiplicity are required"
        );
    }
    for (field, key, replacement) in [
        ("cell", "value", json!(8)),
        ("cell", "containsEncryptedSource", json!(false)),
        ("variantOf", "containsEncryptedSource", Value::Null),
        ("variantOf", "sourceUseSetRef", json!(-1)),
        ("variantOf", "failedSourceUseRefs", json!(["unexpected"])),
    ] {
        let mut changed = full(1);
        *changed
            .get_mut(field)
            .and_then(|cell| cell.get_mut(key))
            .ok_or("missing fixture member")? = replacement;
        assert!(
            rows.deserialize(json!([changed, full(2)])).is_err(),
            "accepted changed {field}.{key}"
        );
    }
    Ok(())
}

#[test]
fn checks_diagnosed_owners_and_dependencies_independently() -> TestResult {
    let mut row = full(1);
    *row.get_mut("cell").ok_or("fixture cell")? = json!({"state":"unreadable","value":null,"sourceUsesRefs":[],
                         "sourceSetComplete":false,"containsEncryptedSource":null});
    let mut expected = owner(1)?;
    expected.digest = fingerprint(json!({
        "index":1,"cell":{"state":"unreadable","value":null,"containsEncryptedSource":null},
        "variantOf":{"state":"absent","value":null,"containsEncryptedSource":true}
    }))?;
    let document = json!([row]);
    for (owner, dependency) in [(false, false), (true, false), (false, true), (true, true)] {
        expected.issues = Issues { owner, dependency };
        let projected = ShipRows(std::slice::from_ref(&expected)).deserialize(&document);
        assert_eq!(
            projected.is_ok(),
            owner && dependency,
            "ordinary gaps require both diagnoses"
        );
    }
    Ok(())
}

#[test]
fn an_unresolved_variant_only_marks_the_owner() -> TestResult {
    let mut row = full(1);
    *row.get_mut("variantOf").ok_or("fixture variant")? = json!({
        "state":"unreadable","value":null,"sourceSetComplete":false,
        "sourceUseSetRef":null,"sourceUsesRefs":[],"failedSourceUseRefs":["failed"],
        "containsEncryptedSource":null
    });
    let issues = super::ship_markers::project(&mut row)?;
    assert!(
        issues.owner && !issues.dependency,
        "variant gaps belong to the owner"
    );
    assert_eq!(
        row.pointer("/variantOf/containsEncryptedSource"),
        Some(&Value::Null),
        "unknown encryption stays unknown"
    );
    Ok(())
}

#[test]
fn reconciles_selected_skipped_and_written_records() -> TestResult {
    let health = json!({"kind":"ships","read":"complete","projection":"complete",
        "sourceInventoryComplete":true,"fieldInventoryComplete":true,
        "failedEntries":[],"failedRecords":[],"failedDerivedProjections":0,
        "writtenRows":2,"sourceRecords":{"projected":2,"selected":3,"intentionallySkipped":1,
        "omittedAfterReadFailure":0,"omittedAfterProjectionFailure":0}});
    let one = std::slice::from_ref(&health);
    verify_counts(one, 2, 1)?;
    assert!(verify_counts(one, 2, 0).is_err(), "missing skip");
    assert!(verify_counts(one, 1, 1).is_err(), "missing row");
    assert!(
        verify_counts(&[health.clone(), health], 2, 1).is_err(),
        "duplicate report"
    );
    Ok(())
}
