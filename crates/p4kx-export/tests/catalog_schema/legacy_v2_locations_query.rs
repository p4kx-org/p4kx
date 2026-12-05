// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Match location-query condition fields by discriminator, including repeated wire paths.

use serde_json::Value;

use super::super::source;
use super::Result;
use crate::{legacy_v2_inventory, schema_navigation};

const ROW: &str = "/contractLocationQueries/[]";

#[test]
fn released_location_queries_keep_each_condition_branch() -> Result {
    let old = legacy_v2_inventory::released_schema()?;
    let current = p4kx_export::catalog_schema();
    let released = schema_navigation::schema_at(&old, ROW)?;
    let projected = schema_navigation::schema_at(&current, ROW)?;
    compare_fields(&old, released, &current, projected, ROW)?;
    let conditions = schema_navigation::schema_at(&current, &format!("{ROW}/conditions/[]"))?;
    let other = source::variant(conditions, "condition", "other")?;
    assert_eq!(
        other.get("deprecated").and_then(Value::as_bool),
        Some(true),
        "other is deprecated"
    );
    let faction = source::variant(conditions, "condition", "factionIdentity")?;
    schema_navigation::schema_from(&current, faction, "factionIdentity/status")?;
    schema_navigation::schema_from(&current, faction, "factionIdentity/guid")?;
    Ok(())
}

fn compare_fields(
    old: &Value,
    before: &Value,
    current: &Value,
    after: &Value,
    path: &str,
) -> Result {
    let before = schema_navigation::resolve(old, before)?;
    let after = schema_navigation::resolve(current, after)?;
    if let Some(branches) = before.get("oneOf").and_then(Value::as_array) {
        for branch in branches {
            let name = branch
                .pointer("/properties/condition/const")
                .and_then(Value::as_str)
                .ok_or("released condition")?;
            compare_fields(
                old,
                branch,
                current,
                source::variant(after, "condition", name)?,
                &format!("{path}/{name}"),
            )?;
        }
        return Ok(());
    }
    compare_type(before, after, path);
    if let Some(items) = before.get("items") {
        let target = after.get("items").ok_or("query array")?;
        compare_fields(old, items, current, target, &format!("{path}/[]"))?;
    }
    if let Some(fields) = before.get("properties").and_then(Value::as_object) {
        let required = after
            .get("required")
            .and_then(Value::as_array)
            .ok_or("required query fields")?;
        for (name, field) in fields {
            let target = after
                .get("properties")
                .and_then(|fields| fields.get(name))
                .ok_or_else(|| format!("missing {path}/{name}"))?;
            assert!(
                required.iter().any(|item| item.as_str() == Some(name)),
                "required {path}/{name}"
            );
            compare_fields(old, field, current, target, &format!("{path}/{name}"))?;
        }
    }
    Ok(())
}

fn compare_type(before: &Value, after: &Value, path: &str) {
    if path.ends_with("/rangeKm") {
        assert_eq!(
            before.get("type"),
            Some(&serde_json::json!(["integer", "null"])),
            "{path}"
        );
        assert_eq!(
            after.get("type"),
            Some(&serde_json::json!(["number", "null"])),
            "{path}"
        );
        assert_eq!(
            after.get("format").and_then(Value::as_str),
            Some("float"),
            "{path}"
        );
    } else {
        for key in ["type", "format", "pattern", "const", "x-values"] {
            assert_eq!(before.get(key), after.get(key), "{path} {key}");
        }
    }
}
