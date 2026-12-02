// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::{Entry, Route, TestResult, dataset_audit::canonical_value};

pub(super) fn validate(routes: Vec<Route>, owners: &BTreeMap<String, Entry>) -> TestResult {
    let mut schema = p4kx_export::catalog_marker_schema();
    let mut properties = Map::new();
    let mut samples = Map::new();
    for route in routes {
        let entry = owners.get(route.dataset).ok_or("missing dataset owner")?;
        let location = format!("/catalog{}", route.dataset);
        let row = canonical_value(&schema, &location, entry.shape)?;
        properties.insert(
            route.dataset.to_owned(),
            json!({"type": "array", "items": row}),
        );
        if samples
            .insert(
                route.dataset.to_owned(),
                serde_json::from_slice(&route.serialized_rows)?,
            )
            .is_some()
        {
            return Err(format!("duplicate marker witness {}", route.dataset).into());
        }
    }
    let definition = schema
        .as_object_mut()
        .ok_or("expected the marker root schema")?;
    let dialect = definition
        .remove("$schema")
        .ok_or("expected the marker schema dialect")?;
    let definitions = definition
        .remove("$defs")
        .ok_or("expected the marker schema definitions")?;
    let scoped = json!({
        "$schema": dialect,
        "$defs": definitions,
        "type": "object",
        "additionalProperties": false,
        "properties": properties,
    });
    let validator = jsonschema::validator_for(&scoped)?;
    let document = Value::Object(samples);
    if let Err(error) = validator.validate(&document) {
        return Err(format!(
            "public SDK result violates the marker schema at {}: {error}",
            error.instance_path()
        )
        .into());
    }
    Ok(())
}
