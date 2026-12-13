// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Check recursive recipe selections, ingredient slots and quality modifiers.

use serde_json::Value;

use super::source::{self, typed, variant};
use super::{COST, OLD, Result, check_shape, schema_at, schema_from};
use crate::legacy_v2_inventory::Inventory;

const MANDATORY: &str = "/tiers/[]/mandatory/";
const OPTIONAL: &str = "/tiers/[]/optional/[]/";

pub(super) fn check_recursion(inventory: &Inventory, schema: &Value) -> Result {
    let actual: Vec<_> = inventory
        .recursion
        .iter()
        .filter_map(|edge| edge.wire.strip_prefix(OLD))
        .collect();
    assert_eq!(
        actual,
        [
            format!("{MANDATORY}options/[]"),
            format!("{OPTIONAL}options/[]")
        ],
        "recursive option occurrences in the released recipe"
    );
    let position = schema_at(schema, &format!("{COST}/position/value"))?;
    variant(position, "type", "mandatory")?;
    let optional = variant(position, "type", "optional")?;
    source::check_paths(schema, optional, &["index"])?;
    let option = variant(position, "type", "option")?;
    source::check_paths(schema, option, &["parent/valueIndex", "index"])
}

pub(super) fn check(old: &Value, from: &str, schema: &Value, field: &str) -> Result {
    if let Some(ingredient) = field.strip_prefix("/ingredients/[]/") {
        return ingredient_field(schema, ingredient);
    }
    let cost = field
        .strip_prefix(MANDATORY)
        .or_else(|| field.strip_prefix(OPTIONAL))
        .ok_or_else(|| format!("unmapped Blueprint field {from}"))?;
    match cost {
        "kind" => {
            let meaning = schema_at(schema, &format!("{COST}/meaning"))?;
            for name in ["select", "resource", "item"] {
                variant(meaning, "type", name)?;
            }
            Ok(())
        }
        "count" => member(schema, "select", "count/value", "ResourceInt64"),
        "options" => member(schema, "select", "options/[]", "SourceValueRef"),
        "compositionInclusion" => {
            typed(schema, &format!("{COST}/context/{cost}"), "SourceValueRef")
        }
        "quantityMultiplier" => {
            check_shape(old, from, schema, &format!("{COST}/context/{cost}/value"))
        }
        "modifiers" => check_shape(old, from, schema, &format!("{COST}/context/modifiers")),
        path if path.starts_with("modifiers/[]/") => modifier(old, from, schema, path),
        _ => ingredient_field(schema, cost),
    }
}

fn ingredient_field(schema: &Value, field: &str) -> Result {
    match field {
        "slot" => member(schema, "select", "debugName", "SourceValueRef"),
        "slotKey" => {
            member(schema, "select", "displayName/value", "GameTextRef")?;
            let meaning = schema_at(schema, &format!("{COST}/meaning"))?;
            assert_eq!(
                variant(meaning, "type", "select")?
                    .pointer("/properties/displayName/x-gameText")
                    .and_then(Value::as_bool),
                Some(true),
                "selection display names carry the game-text marker"
            );
            super::text_routes::check_string(schema, "/texts/gameTexts/[]/key/value")
        }
        "resourceGuid" => member(schema, "resource", "resourceGuid/value", "Guid"),
        "itemGuid" => member(schema, "item", "itemGuid/value", "Guid"),
        "quantityScu" => member(schema, "resource", "quantityScu", "SourcedValueOffloat"),
        "quantityUnits" => member(schema, "item", "quantityUnits/value", "ResourceInt64"),
        "minQuality" => {
            for kind in ["resource", "item"] {
                member(schema, kind, "minQuality/value", "ResourceInt64")?;
            }
            Ok(())
        }
        _ => Err(format!("unmapped Blueprint ingredient or cost field {field}").into()),
    }
}

fn member(schema: &Value, kind: &str, path: &str, expected: &str) -> Result {
    let meaning = schema_at(schema, &format!("{COST}/meaning"))?;
    let branch = variant(meaning, "type", kind)?;
    let actual = schema_from(schema, branch, path)?;
    let target = schema
        .pointer(&format!("/$defs/{expected}"))
        .ok_or("cost member type")?;
    assert_eq!(actual, target, "{kind}/{path} uses {expected}");
    Ok(())
}

fn modifier(old: &Value, from: &str, schema: &Value, path: &str) -> Result {
    let target = format!("{COST}/context/{path}");
    match path {
        "modifiers/[]/ranges" => check_shape(old, from, schema, &target),
        "modifiers/[]/propertyGuid"
        | "modifiers/[]/ranges/[]/atStart"
        | "modifiers/[]/ranges/[]/atEnd" => {
            check_shape(old, from, schema, &format!("{target}/value"))
        }
        "modifiers/[]/ranges/[]/startQuality" | "modifiers/[]/ranges/[]/endQuality" => {
            typed(schema, &format!("{target}/value"), "ResourceInt64")
        }
        "modifiers/[]/ranges/[]/kind" => {
            let variants = schema_at(schema, &target)?
                .get("oneOf")
                .and_then(Value::as_array)
                .ok_or("Blueprint range alternatives")?;
            for kind in ["multiplier", "additive"] {
                assert!(
                    variants
                        .iter()
                        .any(|v| v.get("const").and_then(Value::as_str) == Some(kind)),
                    "missing Blueprint range kind {kind}"
                );
            }
            Ok(())
        }
        _ => Err(format!("unmapped Blueprint modifier {from}").into()),
    }
}
