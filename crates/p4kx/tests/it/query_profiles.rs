// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use serde_json::Value;

/// Removes only detailed proof fields from one full JSON query report for marker comparisons.
pub(crate) fn retain_markers(report: &mut Value) -> Result<(), Box<dyn Error>> {
    let object = report.as_object_mut().ok_or("query report")?;
    let inventory = object.remove("provenance").ok_or("full inventory")?;
    for key in ["sources", "uses"] {
        assert!(
            inventory.get(key).is_some_and(Value::is_array),
            "full inventory contains {key}"
        );
    }
    let fields = object
        .get_mut("fieldOrigins")
        .and_then(Value::as_object_mut)
        .ok_or("field map")?;
    for (path, origin) in fields {
        let field = origin.as_object_mut().ok_or("field origin")?;
        assert!(
            field
                .get("containsEncryptedSource")
                .is_some_and(|marker| marker.is_boolean() || marker.is_null()),
            "{path} has an encryption marker"
        );
        assert!(
            field
                .remove("sourceUsesRefs")
                .is_some_and(|refs| refs.is_array()),
            "{path} retains uses"
        );
        assert!(
            field
                .remove("sourceSetComplete")
                .is_some_and(|complete| complete.is_boolean()),
            "{path} retains completeness"
        );
    }
    Ok(())
}
