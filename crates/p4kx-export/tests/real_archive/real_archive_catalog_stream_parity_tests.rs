// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::DatasetAvailability;
use serde_json::Value;

use super::{
    DefinitionOwner, OrderedRows, PhysicalSlot, Projection, RowDigest, StreamedRowPaths,
    TestResult, fingerprint, measurement, project_tables, verify_tables,
};

#[test]
fn streamed_component_tables_keep_physical_slots_scoped_to_each_path() -> TestResult {
    let first = test_component_row("port");
    let second = test_component_row("bound");
    let rows = [test_row_digest(&first)?, test_row_digest(&second)?];
    let paths = ["/configurations/ports", "/configurations/bounds"];
    let available = [DatasetAvailability::Available; 2];
    let mut capture = measurement::normal_capture();
    project_tables(&mut capture, &paths, &available, &rows, |_, rows| {
        Projection::StreamRows(rows)
    })?;
    let document = |port: &Value| {
        serde_json::json!({"configurations": {
            "ports": {"availability": "available", "rows": [port]},
            "bounds": {"availability": "available", "rows": [&second]}
        }})
    };
    let json = serde_json::to_vec(&document(&first))?;
    let observed = capture.read(json.as_slice())?;
    verify_tables(&observed, &paths, &available, &rows)?;
    let swapped = serde_json::to_vec(&document(&second))?;
    assert!(
        capture.read(swapped.as_slice()).is_err(),
        "the same physical slot in another family cannot replace this table's row"
    );
    assert!(
        verify_tables(
            &observed,
            &paths,
            &[DatasetAvailability::Absent, DatasetAvailability::Available],
            &rows,
        )
        .is_err(),
        "the retained declaration state is checked for each path"
    );
    Ok(())
}

#[cfg(test)]
fn test_component_row(label: &str) -> Value {
    serde_json::json!({
        "ownerRecordIndex": {"state": "present", "value": 7},
        "componentOrdinal": {"state": "present", "value": 2},
        "label": label
    })
}

#[cfg(test)]
fn test_row_digest(row: &Value) -> TestResult<RowDigest> {
    let slot = PhysicalSlot {
        record_index: 7,
        component_ordinal: 2,
    };
    let mut ordered = OrderedRows::default();
    ordered.append(slot, fingerprint(row.clone())?)?;
    Ok(ordered.finish())
}

#[test]
fn streamed_loadout_array_checks_canonical_physical_owners() -> TestResult {
    use serde_json::json;

    let owner = DefinitionOwner::Loadout;
    let entity_guid = json!({"state":"present","value":"00000000-0000-0000-0000-000000000007"});
    let first = json!({
        "entityGuid": &entity_guid,
        "sourceRecordIndex":{"state":"present","value":3}
    });
    let second = json!({
        "entityGuid": &entity_guid,
        "sourceRecordIndex":{"state":"present","value":8}
    });
    let mut expected = OrderedRows::with_definition(owner);
    for row in [&first, &second] {
        expected.append_encounter_row(owner.key(row)?, fingerprint(row.clone())?)?;
    }
    let rows = [expected.finish()];
    let paths = StreamedRowPaths::Arrays(["/loadouts"]);
    let available = [DatasetAvailability::Available];
    let mut capture = measurement::normal_capture();
    paths.project(&mut capture, &available, &rows, |_, rows| {
        Projection::StreamRows(rows)
    })?;

    let complete = serde_json::to_vec(&json!({"loadouts":[first, second]}))?;
    let decoded = capture.read(complete.as_slice())?;
    paths.verify(&decoded, &available, &rows)?;
    let missing = capture.read(b"{}".as_slice())?;
    assert!(
        paths.verify(&missing, &available, &rows).is_err(),
        "a missing Loadout array differs from a matching array"
    );
    for changed in [
        json!({"loadouts":{"rows":[first, second]}}),
        json!({"loadouts":[second, first]}),
        json!({"loadouts":[first, first]}),
        json!({"loadouts":[first, {"recordIndex":8}]}),
        json!({"loadouts":[first, {"sourceRecordIndex":8}]}),
        json!({"loadouts":[first, {"sourceRecordIndex":{"state":"absent","value":8}}]}),
    ] {
        let bytes = serde_json::to_vec(&changed)?;
        assert!(
            capture.read(bytes.as_slice()).is_err(),
            "the physical Loadout array is exact: {changed}"
        );
    }
    Ok(())
}
