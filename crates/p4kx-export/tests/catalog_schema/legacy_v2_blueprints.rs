// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Trace released recipe fields through the physical Blueprint, its tiers and its presentation.

use serde_json::Value;

use super::source::{self, typed, variant};
use super::text_routes::{self, TextDomain, TextPresence};
use super::{Result, check_shape, schema_at};
use crate::legacy_v2_inventory::{self, Inventory};
use crate::schema_navigation::schema_from;

#[path = "legacy_v2_blueprints_costs.rs"]
mod costs;

const OLD: &str = "/blueprints/[]";
const DEFINITION: &str = "/definitions/blueprints/rows/[]";
const PRESENTATION: &str = "/projections/blueprintPresentation/rows/[]";
const TIER: &str = "/configurations/blueprintTiers/rows/[]";
const COST: &str = "/configurations/blueprintTiers/rows/[]/costs/[]";

#[test]
fn released_recipe_fields_follow_physical_tiers_and_cost_links() -> Result {
    let old = legacy_v2_inventory::released_schema()?;
    let inventory = Inventory::collect(&old)?;
    let schema = p4kx_export::catalog_schema();
    check_joins(&schema)?;
    costs::check_recursion(&inventory, &schema)?;
    let fields = super::family_fields(&inventory, "blueprints")?;
    assert!(!fields.is_empty(), "released Blueprint fields");
    for field in fields {
        check_field(&old, field, &schema)?;
    }
    Ok(())
}

fn check_joins(schema: &Value) -> Result {
    let owner = schema_at(schema, DEFINITION)?;
    source::check_paths(schema, owner, &["inputRef", "recordIndex/value"])?;
    for table in [PRESENTATION, TIER] {
        let link = schema_at(schema, &format!("{table}/blueprint"))?;
        source::check_paths(schema, link, &["inputRef", "recordIndex"])?;
    }
    for link in [
        format!("{PRESENTATION}/firstTier"),
        format!("{PRESENTATION}/ingredients/[]/cost"),
        format!("{PRESENTATION}/ingredients/[]/slot"),
        format!("{PRESENTATION}/dismantle/value/tier"),
        format!("{TIER}/source"),
        format!("{COST}/source"),
    ] {
        typed(schema, &link, "SourceValueRef")?;
    }
    let arena = schema_at(schema, &format!("{DEFINITION}/source"))?;
    let payload = source::arena(schema, arena, "roots")?;
    let string = variant(payload, "type", "string")?;
    let text = schema_from(schema, string, "value")?;
    for domain in ["public", "gameText"] {
        let branch = variant(text, "type", domain)?;
        source::check_paths(schema, branch, &["sourceText"])?;
    }
    let option = variant(payload, "type", "enum")?;
    source::check_paths(schema, option, &["value"])
}

fn check_field(old: &Value, field: &str, schema: &Value) -> Result {
    let from = format!("{OLD}{field}");
    let target = match field {
        "/guid" | "/className" | "/recordPath" => format!("{DEFINITION}{field}/value"),
        "/key" => format!("{DEFINITION}/className/value"),
        "/categoryGuid" => format!("{PRESENTATION}/category/value"),
        "/producedItemGuid" => format!("{PRESENTATION}/producedItem/value"),
        "/defaultAvailable" => format!("{PRESENTATION}/defaultAvailable/value"),
        "/dismantle" => format!("{PRESENTATION}/dismantle/value"),
        "/dismantle/processGuid" => format!("{PRESENTATION}/dismantle/value/processGuid"),
        "/dismantle/tierIndex" => format!("{TIER}/tierIndex/value"),
        "/name" => {
            return text_routes::check_text_route(
                schema,
                PRESENTATION,
                "name",
                TextDomain::GameText,
                TextPresence::Direct,
            );
        }
        "/name/key" => "/texts/gameTexts/[]/key/value".to_owned(),
        "/name/en" | "/name/de" => {
            "/texts/gameTexts/[]/translations/value/*/displayText/value".to_owned()
        }
        "/ingredients" => format!("{PRESENTATION}/ingredients"),
        "/tiers" => "/configurations/blueprintTiers/rows".to_owned(),
        "/craftTimeSeconds" | "/tiers/[]/craftTimeSeconds" => {
            return typed(
                schema,
                &format!("{TIER}/craftTimeSeconds/value"),
                "ResourceInt64",
            );
        }
        "/tiers/[]/mandatory" => {
            return typed(schema, &format!("{TIER}/mandatory"), "SourceValueRef");
        }
        "/tiers/[]/optional" => {
            return typed(schema, &format!("{TIER}/optional/[]"), "SourceValueRef");
        }
        _ => return costs::check(old, &from, schema, field),
    };
    check_shape(old, &from, schema, &target)
}
