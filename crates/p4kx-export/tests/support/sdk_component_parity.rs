// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::{ComponentValues, EquipmentSnapshot};
use p4kx_extraction::EvidenceStatus;
use serde::Serialize;
use serde_json::Value;

pub(super) fn check(
    checked: &EquipmentSnapshot<'_, impl Serialize>,
    values: &ComponentValues<'_, impl Serialize>,
) -> Result<(), Box<dyn std::error::Error>> {
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "values-only reads must not claim evidence"
    );
    assert_eq!(values.build, checked.build(), "Archive build");
    let mut expected = serde_json::to_value(checked.rows())?;
    let fields = replace_markers(&mut expected);
    assert_eq!(fields > 0, !checked.rows().is_empty(), "checked fields");
    assert_eq!(
        serde_json::to_value(&values.rows)?,
        expected,
        "all selected fields"
    );
    assert_eq!(
        serde_json::to_value(values.availability)?,
        serde_json::to_value(checked.availability())?,
        "declaration"
    );
    let coverage = checked.coverage();
    assert_eq!(
        values.selection.unreadable_headers, coverage.unreadable_headers,
        "headers"
    );
    assert_eq!(
        values.selection.unreadable_bodies, coverage.unreadable_bodies,
        "bodies"
    );
    assert_eq!(
        values.selection.skipped_leftovers, coverage.skipped_leftovers,
        "leftovers"
    );
    Ok(())
}

fn replace_markers(value: &mut Value) -> usize {
    match value {
        Value::Array(rows) => rows.iter_mut().map(replace_markers).sum(),
        Value::Object(fields) => {
            let found = fields.remove("containsEncryptedSource").is_some();
            if found {
                fields.insert("evidence".into(), Value::from("unassessed"));
            }
            usize::from(found) + fields.values_mut().map(replace_markers).sum::<usize>()
        }
        _ => 0,
    }
}
