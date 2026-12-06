// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde::de::DeserializeSeed as _;
use serde_json::{Value, json};

use super::rows::{Definitions, Output};
use super::{DEFINITIONS, Tables, TestResult};
use crate::real_archive_catalog_table_parity as parity;

fn compare(marker: &[Value], full: Value) -> TestResult<Value> {
    let mut output = Output::default();
    output.append(DEFINITIONS, marker)?;
    let mut tables = Tables::new();
    output.finish(&mut tables)?;
    Ok(tables
        .remove(DEFINITIONS)
        .ok_or("missing test sequence")?
        .deserialize(full)?)
}

#[test]
fn every_field_and_marker_survives_the_ordered_comparison() -> TestResult {
    let first = json!({"id":1,"extra":null,"nested":[{"value":true,"origin":{
    "containsEncryptedSource":true,"sourceUsesRefs":["a"],"sourceSetComplete":true
    }}]});
    let second = json!({"id":2,"array":[1,2]});
    let mut marker = first.clone();
    parity::project_full_value(&mut marker)?;
    let sdk = [marker, second.clone()];
    assert_eq!(
        compare(&sdk, json!([first, second]))?,
        2,
        "both original rows match"
    );
    for changed in [
        json!([second, first]),
        json!([first]),
        json!([first, second, second]),
        json!([first,{"id":2,"array":[2,1]}]),
        json!([first,{"id":2,"array":[1,2],"extra":null}]),
        json!([first,{"id":"2","array":[1,2]}]),
    ] {
        assert!(
            compare(&sdk, changed).is_err(),
            "a changed table was accepted"
        );
    }
    let mut changed = first.clone();
    *changed
        .pointer_mut("/nested/0/origin/containsEncryptedSource")
        .ok_or("marker fixture")? = json!(false);
    assert!(
        compare(&sdk, json!([changed, second])).is_err(),
        "changed encryption marker"
    );
    changed = first;
    changed
        .as_object_mut()
        .ok_or("object fixture")?
        .remove("extra")
        .ok_or("explicit null fixture")?;
    assert!(
        compare(&sdk, json!([changed, second])).is_err(),
        "missing field differs from explicit null"
    );
    Ok(())
}

#[test]
fn physical_union_accepts_only_consistent_repeats_in_catalog_order() -> TestResult {
    let a = json!({"id":1});
    let b = json!({"id":2});
    let c = json!({"id":3});
    let first = parity::fingerprint(a.clone())?;
    let second = parity::fingerprint(b.clone())?;
    let third = parity::fingerprint(c.clone())?;
    let mut definitions = Definitions::default();
    definitions.retain(2, "b".into(), third, true, false)?;
    definitions.retain(2, "b".into(), third, false, false)?;
    definitions.retain(7, "a".into(), second, false, true)?;
    definitions.retain(7, "a".into(), second, false, true)?;
    definitions.retain(3, "a".into(), first, false, true)?;
    assert!(
        definitions
            .retain(2, "b".into(), third, true, false)
            .is_err(),
        "duplicate independent definition"
    );
    assert!(
        definitions
            .retain(7, "a".into(), third, false, true)
            .is_err(),
        "changed dependency payload"
    );
    assert!(
        definitions
            .retain(7, "b".into(), second, false, true)
            .is_err(),
        "changed physical GUID"
    );
    assert!(
        definitions
            .retain(9, "b".into(), second, false, false)
            .is_err(),
        "missing independent definition"
    );
    let mut output = Output::default();
    definitions.append(&mut output)?;
    let mut tables = Tables::new();
    let claim = output.finish(&mut tables)?;
    assert_eq!(
        claim.get("counts"),
        Some(&json!({"direct":1,"dependencyOnly":2})),
        "count each physical row once"
    );
    let digest = tables.remove(DEFINITIONS).ok_or("missing union")?;
    assert_eq!(
        digest.deserialize(json!([a, b, c]))?,
        3,
        "GUID order breaks ties by physical index"
    );
    Ok(())
}

#[test]
fn direct_order_is_checked_before_merging_dependencies() -> TestResult {
    let digest = parity::fingerprint(json!({"id": 1}))?;
    let mut rows = Definitions::default();
    rows.retain(4, "b".into(), digest, true, false)?;
    rows.retain(9, "a".into(), digest, false, true)?;
    assert!(rows.retain(5, "a".into(), digest, true, false).is_err());
    assert!(rows.retain(3, "b".into(), digest, true, false).is_err());
    rows.retain(5, "b".into(), digest, true, false)?;
    rows.retain(1, "c".into(), digest, true, false)?;
    Ok(())
}

#[test]
fn no_empty_or_duplicate_table_can_complete_the_comparison() -> TestResult {
    let mut tables = Tables::new();
    assert!(
        Output::default().finish(&mut tables).is_err(),
        "empty result is insufficient"
    );
    for duplicate in [false, true] {
        let mut output = Output::default();
        output.append(DEFINITIONS, &[json!({"id":1})])?;
        assert_eq!(
            output.finish(&mut tables).is_err(),
            duplicate,
            "each table is admitted exactly once"
        );
    }
    assert!(super::ordered(tables).is_err(), "six missing tables");
    Ok(())
}
