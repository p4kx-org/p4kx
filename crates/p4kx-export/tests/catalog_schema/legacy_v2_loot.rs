// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Follow released loot projections, sourced legacy terms, placements and recursive pool filters.

use serde_json::Value;

use super::{Result, source, text_routes};
use crate::legacy_v2_inventory::{self, Inventory};
use crate::schema_navigation;

#[test]
fn released_loot_views_retain_fields_and_join_physical_sources() -> Result {
    let old = legacy_v2_inventory::released_schema()?;
    let inventory = Inventory::collect(&old)?;
    let schema = p4kx_export::catalog_schema();
    for family in ["lootTables", "lootArchetypes"] {
        let row = format!("/{family}/[]");
        for field in super::family_fields(&inventory, family)? {
            let path = format!("{row}{field}");
            check_view(&old, &schema, &path)?;
        }
        let owner = format!("/definitions/{family}/rows/[]");
        let definition = schema_navigation::schema_at(&schema, &owner)?;
        source::arena(&schema, definition, "fields")?;
        for key in ["recordIndex", "guid"] {
            let view = schema_navigation::schema_at(&schema, &format!("{row}/{key}"))?;
            let original =
                schema_navigation::schema_from(&schema, definition, &format!("{key}/value"))?;
            for attr in ["type", "format", "pattern"] {
                assert_eq!(view.get(attr), original.get(attr), "{family} {key} {attr}");
            }
        }
        let entry = format!("{row}/entries/[]");
        source::typed(
            &schema,
            &format!("{entry}/weightSource/value"),
            "SourceValueRef",
        )?;
        if family == "lootTables" {
            for pointer in ["dupeLimitSource", "archetype/[]/weightSource"] {
                source::typed(
                    &schema,
                    &format!("{entry}/{pointer}/value"),
                    "SourceValueRef",
                )?;
            }
        }
    }
    Ok(())
}

fn check_view(old: &Value, schema: &Value, path: &str) -> Result {
    let (owner, name) = path.rsplit_once('/').ok_or("loot field")?;
    for document in [old, schema] {
        let parent = schema_navigation::schema_at(document, owner)?;
        let keys = parent
            .get("required")
            .and_then(Value::as_array)
            .ok_or("required loot keys")?;
        assert!(
            keys.iter().any(|key| key.as_str() == Some(name)),
            "required {path}"
        );
    }
    let before = schema_navigation::schema_at(old, path)?;
    let after = schema_navigation::schema_at(schema, path)?;
    for key in ["type", "format", "minimum", "pattern"] {
        assert_eq!(before.get(key), after.get(key), "{path} {key}");
    }
    if before.get("items").is_some() {
        let prior = schema_navigation::schema_from(old, before, "[]")?;
        let item = schema_navigation::schema_from(schema, after, "[]")?;
        if prior.get("format").and_then(Value::as_str) == Some("uuid") {
            assert_eq!(item, prior, "{path} preserves GUID slots");
        }
    }
    Ok(())
}

#[test]
fn released_legacy_terms_and_placed_counts_have_sourced_routes() -> Result {
    let old = legacy_v2_inventory::released_schema()?;
    let inventory = Inventory::collect(&old)?;
    let schema = p4kx_export::catalog_schema();
    for family in ["legacyLootTables", "legacyLootArchetypes", "lootContainers"] {
        let row = format!("/{family}/[]");
        if family != "lootContainers" {
            source::arena(
                &schema,
                schema_navigation::schema_at(&schema, &row)?,
                "fields",
            )?;
        }
        for field in super::family_fields(&inventory, family)? {
            let before = schema_navigation::schema_at(&old, &format!("{row}{field}"))?;
            let target = sourced_path(&row, field);
            schema_navigation::schema_at(&schema, &format!("{target}/state"))?;
            check_term(&schema, before, &format!("{target}/value"))?;
        }
    }
    Ok(())
}

fn sourced_path(row: &str, field: &str) -> String {
    let mut path = row.to_owned();
    for part in field.split('/').skip(1) {
        if path != row && !path.ends_with("/tagCounts/value/[]") {
            path.push_str("/value");
        }
        path.push('/');
        path.push_str(part);
    }
    path
}

fn check_term(schema: &Value, before: &Value, target: &str) -> Result {
    let after = schema_navigation::schema_at(schema, target)?;
    match before.get("format").and_then(Value::as_str) {
        Some("float" | "int64") => source::typed(schema, target, "ResourceNumber"),
        Some("uuid") => source::typed(schema, target, "Guid"),
        Some("uint32") => {
            assert_eq!(
                after.get("format").and_then(Value::as_str),
                Some("uint32"),
                "{target} count"
            );
            Ok(())
        }
        Some(format) => Err(format!("unmapped {format} term {target}").into()),
        None if before.get("items").is_some() => {
            let item = schema_navigation::schema_from(schema, after, "[]")?;
            if before.pointer("/items/$ref").and_then(Value::as_str) == Some("#/$defs/Guid") {
                source::typed(schema, &format!("{target}/[]/value"), "Guid")?;
            } else {
                assert_eq!(
                    item.get("type").and_then(Value::as_str),
                    Some("object"),
                    "{target} slots"
                );
            }
            Ok(())
        }
        None if before.get("properties").is_some() => {
            assert!(after.get("properties").is_some(), "{target} object");
            Ok(())
        }
        None => text_routes::check_string(schema, target),
    }
}

#[test]
fn released_recursive_filter_fields_have_source_graph_carriers() -> Result {
    let inventory = Inventory::collect(&legacy_v2_inventory::released_schema()?)?;
    let schema = p4kx_export::catalog_schema();
    let row = "/definitions/lootPoolFilters/rows/[]";
    let owner = schema_navigation::schema_at(&schema, row)?;
    let payload = source::arena(&schema, owner, "fields")?;
    let structure = source::variant(payload, "type", "struct")?;
    let reference = source::variant(payload, "type", "recordReference")?;
    let array = source::variant(payload, "type", "array")?;
    for field in super::family_fields(&inventory, "lootPoolFilters")? {
        match field {
            header if super::HEADER.contains(&header) => {
                text_routes::check_string(&schema, &format!("{row}{header}/value"))?;
            }
            "/filter" | "/filter/filters/[]/filter" => {
                source::check_paths(&schema, structure, &["fields/[]/value/valueIndex"])?;
            }
            "/filter/nodeType" => source::check_paths(&schema, structure, &["sourceType/value"])?,
            "/filter/filters" => source::check_paths(&schema, array, &["elements/[]/valueIndex"])?,
            "/filter/filterGuid" | "/filter/positiveTagGuids" | "/filter/negativeTagGuids" => {
                source::check_paths(&schema, reference, &["value/guid/value", "value/status"])?;
            }
            "/filter/filters/[]/name" | "/filter/filters/[]/mode" => {
                check_labels(&schema, payload)?;
            }
            _ => return Err(format!("unmapped pool filter field {field}").into()),
        }
    }
    let edges: Vec<_> = inventory
        .recursion
        .iter()
        .map(|address| address.wire.as_str())
        .filter(|wire| wire.starts_with("/lootPoolFilters/"))
        .collect();
    assert_eq!(
        edges,
        ["/lootPoolFilters/[]/filter/filters/[]/filter"],
        "released recursive filter edge"
    );
    Ok(())
}

fn check_labels(schema: &Value, payload: &Value) -> Result {
    let string = source::variant(payload, "type", "string")?;
    let text = schema_navigation::schema_from(schema, string, "value")?;
    for domain in ["public", "gameText"] {
        source::check_paths(
            schema,
            source::variant(text, "type", domain)?,
            &["sourceText"],
        )?;
    }
    source::check_paths(
        schema,
        source::variant(payload, "type", "enum")?,
        &["value"],
    )
}
