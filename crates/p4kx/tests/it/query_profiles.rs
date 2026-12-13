// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use assert_cmd::Command;
use serde_json::Value;

/// Returns the full report after checking that the default preserves every payload and marker.
pub(crate) fn checked_full(
    command: &mut Command,
    exit: i32,
    project: impl FnOnce(&mut Value) -> Result<(), Box<dyn Error>>,
) -> Result<Value, Box<dyn Error>> {
    let defaults = read(command, exit)?;
    let full = read(command.args(["--provenance", "full"]), exit)?;
    let mut expected = full.clone();
    project(&mut expected)?;
    assert_eq!(
        defaults, expected,
        "default query preserves values and markers"
    );
    Ok(full)
}

fn read(command: &mut Command, exit: i32) -> Result<Value, Box<dyn Error>> {
    let output = command.output()?;
    assert_eq!(output.status.code(), Some(exit), "query result: {output:?}");
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// Removes only detailed proof fields from one full JSON query report for marker comparisons.
pub(crate) fn retain_markers(report: &mut Value) -> Result<(), Box<dyn Error>> {
    retain_field_markers(report, "fieldOrigins", "provenance")
}

/// Projects one named field map while preserving any other map in the same report.
pub(crate) fn retain_field_markers(
    report: &mut Value,
    fields_key: &str,
    inventory_key: &str,
) -> Result<(), Box<dyn Error>> {
    let object = report.as_object_mut().ok_or("query report")?;
    let inventory = object.remove(inventory_key).ok_or("full inventory")?;
    for key in ["sources", "uses"] {
        assert!(
            inventory.get(key).is_some_and(Value::is_array),
            "full inventory contains {key}"
        );
    }
    let fields = object
        .get_mut(fields_key)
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
