// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Collects physical inputs and their ancestors for retained Full rows.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use super::TestResult;

pub(super) fn collect_input_refs(value: &Value, sources: &mut HashSet<String>) -> TestResult {
    match value {
        Value::Array(values) => {
            for value in values {
                collect_input_refs(value, sources)?;
            }
        }
        Value::Object(fields) => {
            for (name, field) in fields {
                if name == "inputRef" {
                    let reference = field.as_str().ok_or("a physical inputRef is not an ID")?;
                    if !sources.contains(reference) {
                        sources.insert(reference.to_owned());
                    }
                } else {
                    collect_input_refs(field, sources)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn collect_lineage<'sources>(
    sources: &'sources HashMap<String, Vec<String>>,
    physical: &mut HashSet<&'sources str>,
    source: &str,
) -> TestResult {
    if physical.contains(source) {
        return Ok(());
    }
    let (source, _) = sources
        .get_key_value(source)
        .ok_or("a retained Full use has no physical source")?;
    let mut pending = vec![source.as_str()];
    while let Some(id) = pending.pop() {
        if physical.insert(id) {
            let parents = sources
                .get(id)
                .ok_or("a retained Full physical ancestor is absent")?;
            pending.extend(parents.iter().map(String::as_str));
        }
    }
    Ok(())
}
