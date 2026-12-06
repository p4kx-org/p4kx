// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::DatasetAvailability;
use serde_json::{Value, json};

use super::super::fingerprint;
use super::{OrderedRows, RetainedOriginClosure, StreamedRowPaths, TestResult};
use crate::catalog_capture::CatalogCapture;

fn compare(path: &str, marker: Value, full: &Value) -> TestResult<(usize, usize)> {
    let paths = StreamedRowPaths::Arrays([path]);
    let mut rows = OrderedRows::in_wire_order();
    rows.use_marker_projection()?;
    rows.append_row(fingerprint(marker)?)?;
    let rows = [rows.finish()];
    let states = [DatasetAvailability::Available];
    let origins = RetainedOriginClosure::default();
    let mut capture = CatalogCapture::default();
    paths.project_retained(&mut capture, &states, &rows, &origins)?;
    origins.project(&mut capture);
    let document = json!({
        (path.trim_start_matches('/')): [full],
        "provenance": {
            "sources": [{"id":"entry","ancestors":[]}],
            "uses": [{"id":"field","source":"entry"}]
        }
    });
    let bytes = serde_json::to_vec(&document)?;
    let observed = capture.read(bytes.as_slice())?;
    paths.verify(&observed, &states, &rows)?;
    origins.finish(&observed, || Err("unexpected inventory replay".into()))
}

#[test]
fn empty_property_sets_keep_their_identity_and_null_slots() -> TestResult {
    let path = "/missionPropertySets";
    for properties in [json!([]), json!([null, null])] {
        let row = json!({"recordGuid":"owner","properties":properties});
        assert_eq!(compare(path, row.clone(), &row)?, (0, 0));
        let other = json!({"recordGuid":"other","properties":properties});
        assert!(compare(path, row.clone(), &other).is_err(), "owner changed");
        let missing_slot = json!({"recordGuid":"owner","properties":[null]});
        assert!(
            compare(path, row, &missing_slot).is_err(),
            "slot count changed"
        );
    }
    Ok(())
}

#[test]
fn only_explicit_empty_property_slots_may_lack_contributors() {
    for row in [
        json!({}),
        json!({"properties":null}),
        json!({"properties":{}}),
        json!({"properties":[{}]}),
    ] {
        assert!(compare("/missionPropertySets", row.clone(), &row).is_err());
    }
    let row = json!({"properties":[]});
    assert!(compare("/contractScenarios", row.clone(), &row).is_err());
}

#[test]
fn each_declared_property_needs_its_own_resolvable_source() -> TestResult {
    let path = "/missionPropertySets";
    let marker = json!({"fieldOrigins":{"/token":{"containsEncryptedSource":false}}});
    let full = json!({"fieldOrigins":{"/token":{
        "containsEncryptedSource":false,"sourceUsesRefs":["field"],"sourceSetComplete":true
    }}});
    let expected = json!({"properties":[null,marker]});
    let actual = json!({"properties":[null,full]});
    assert_eq!(compare(path, expected.clone(), &actual)?, (1, 1));
    let mut missing = full.clone();
    missing["fieldOrigins"]["/token"]["sourceUsesRefs"] = json!(["missing"]);
    assert!(compare(path, expected, &json!({"properties":[null,missing]})).is_err());
    assert!(
        compare(
            path,
            json!({"properties":[marker,marker]}),
            &json!({"properties":[full,marker]}),
        )
        .is_err()
    );
    Ok(())
}
