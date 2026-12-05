// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use serde_json::map::Entry;
use serde_json::{Map, Value};

use super::TestResult;

pub(super) fn select_export_rows<'document>(
    document: &'document Value,
    path: &str,
    mut needed: HashSet<&str>,
    mut select: impl FnMut(&'document str, &'document Value) -> TestResult,
) -> TestResult {
    let rows = document
        .pointer(path)
        .and_then(Value::as_array)
        .ok_or("missing source inventory in standalone export")?;
    for row in rows {
        let id = row
            .get("id")
            .and_then(Value::as_str)
            .ok_or("source identity")?;
        if needed.remove(id) {
            select(id, row)?;
        }
    }
    if !needed.is_empty() {
        return Err("unresolved source reference in standalone export".into());
    }
    Ok(())
}

pub(super) fn verify_inventory(
    path: &str,
    actual: Option<&Value>,
    expected: &Map<String, Value>,
) -> TestResult {
    if actual.and_then(Value::as_object) != Some(expected) {
        return Err(format!("Catalog and SDK contributing provenance differ at {path}").into());
    }
    Ok(())
}

pub(super) fn retain(rows: &mut Map<String, Value>, id: String, row: Value) -> TestResult {
    match rows.entry(id) {
        Entry::Occupied(existing) if existing.get() == &row => Ok(()),
        Entry::Occupied(_) => Err("the SDK produced conflicting source observations".into()),
        Entry::Vacant(slot) => {
            slot.insert(row);
            Ok(())
        }
    }
}
