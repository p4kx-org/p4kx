// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::Value;

use super::{DefinitionOwner, OrderedRows, StreamedDefinitionDigests, TestResult};

#[test]
fn sorted_marker_rows_keep_guid_siblings_and_compare_the_exact_full_sequence() -> TestResult {
    use p4kx_export::catalog_queries::DatasetAvailability;
    use serde::de::DeserializeSeed as _;
    use serde_json::json;

    let directory = tempfile::tempdir()?;
    let mut proof = StreamedDefinitionDigests::new(directory.path(), [DefinitionOwner::Record]);
    let marker = |index| {
        json!({
            "recordIndex": {"state": "present", "value": index, "containsEncryptedSource": false}
        })
    };
    proof.retain_sorted_markers(0, |retain| {
        for (guid, index) in [("b", 1), ("a", 2), ("a", 3)] {
            retain((guid, index), marker(index))?;
        }
        Ok(DatasetAvailability::Available)
    })?;
    let [expected] = proof.rows.rows.map(OrderedRows::finish);
    let full = |index| {
        let mut row = marker(index);
        row["recordIndex"]["sourceUsesRefs"] = json!(["header"]);
        row["recordIndex"]["sourceSetComplete"] = Value::Bool(true);
        row
    };
    let correct = json!([full(2), full(3), full(1)]);
    assert_eq!(
        expected.deserialize(&correct)?,
        json!(3),
        "GUID order then physical index"
    );
    let mut changed = correct;
    *changed
        .pointer_mut("/1/recordIndex/containsEncryptedSource")
        .ok_or("fixture marker")? = Value::Bool(true);
    for rows in [
        json!([full(1), full(2), full(3)]),
        json!([full(2), full(1)]),
        json!([full(2), full(2), full(1)]),
        changed,
    ] {
        assert!(
            expected.deserialize(&rows).is_err(),
            "order, multiplicity and markers are exact"
        );
    }
    Ok(())
}

#[test]
fn sorted_marker_rows_reject_duplicate_keys_and_full_references() -> TestResult {
    use p4kx_export::catalog_queries::DatasetAvailability;
    use serde_json::json;

    let directory = tempfile::tempdir()?;
    let row = json!({"recordIndex": {"state":"present", "value":1}});
    let mut leaked = row.clone();
    leaked["recordIndex"]["sourceUsesRefs"] = json!(["header"]);
    for rows in [vec![row.clone(), row], vec![leaked]] {
        let mut proof = StreamedDefinitionDigests::new(directory.path(), [DefinitionOwner::Record]);
        let result = proof.retain_sorted_markers(0, |retain| {
            for value in rows {
                retain(1, value)?;
            }
            Ok(DatasetAvailability::Available)
        });
        assert!(
            result.is_err(),
            "duplicate keys and source references must fail"
        );
    }
    Ok(())
}
