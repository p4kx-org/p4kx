// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Check entry points for released template sections and their physical source joins.

use serde_json::Value;

use super::super::source;
use super::text_routes::{self, TextDomain, TextPresence};
use super::{Result, Routes};
use crate::legacy_v2_inventory::{self, Inventory};
use crate::schema_navigation;

const OWNER: &str = "/definitions/contractTemplates/rows/[]";
const CONTEXT: &str = "/configurations/contractTemplates/rows/[]";

#[test]
fn released_template_sections_have_entry_points() -> Result {
    let old = legacy_v2_inventory::released_schema()?;
    let inventory = Inventory::collect(&old)?;
    let schema = p4kx_export::catalog_schema();
    let remaining = inventory
        .fields
        .iter()
        .filter_map(|address| address.wire.strip_prefix("/contractTemplates/[]"))
        .filter(|path| path.starts_with('/') && path.matches('/').count() == 1)
        .collect();
    let mut routes = Routes {
        schema: &schema,
        remaining,
    };
    for field in super::super::HEADER {
        routes.scalar(field, &format!("{OWNER}{field}/value"), "string")?;
    }
    let owner = schema_navigation::schema_at(&schema, OWNER)?;
    let context = schema_navigation::schema_at(&schema, CONTEXT)?;
    for (left, right) in [
        ("inputRef", "template/inputRef"),
        ("recordIndex/value", "template/recordIndex"),
    ] {
        assert_eq!(
            schema_navigation::schema_from(&schema, owner, left)?,
            schema_navigation::schema_from(&schema, context, right)?,
            "{left} join"
        );
    }
    source::arena(
        &schema,
        schema_navigation::schema_from(&schema, owner, "source")?,
        "roots",
    )?;
    check_inputs(&mut routes, context)?;
    routes.take("/contractProperties")?;
    routes.take("/missionFlow")?;
    source::mission_declarations(&schema, owner, "contractTemplate")?;
    check_pools(&mut routes, context)?;
    routes.finish("contractTemplates sections")
}

fn check_inputs(routes: &mut Routes<'_>, context: &Value) -> Result {
    let schema = routes.schema;
    let inputs: &[(&str, &[&str])] = &[
        (
            "displayInfo",
            &[
                "illegal",
                "missionTypeGuid",
                "preShowObjectives",
                "showLifeTimeInMobiGlas",
                "title",
            ],
        ),
        ("contractClass", &["autoFinish", "classType", "settings"]),
        ("notForRelease", &["notForRelease"]),
        ("workInProgress", &["workInProgress"]),
        ("objectiveTokens", &["objectives"]),
        ("partialRewardPayout", &["partialPayout"]),
        ("modifiers", &["modifiers"]),
        ("owner", &["owner"]),
        ("startComms", &["startComms"]),
        ("endComms", &["endComms"]),
    ];
    for &(input, released) in inputs {
        for field in released {
            routes.take(&format!("/{field}"))?;
        }
        let section = schema_navigation::schema_from(schema, context, &format!("inputs/{input}"))?;
        check_input_binding(schema, section)?;
    }
    text_routes::check_text_route(
        schema,
        &format!("{CONTEXT}/localizations/[]"),
        "text",
        TextDomain::GameText,
        TextPresence::Direct,
    )?;
    source::check_paths(
        schema,
        context,
        &[
            "title/valueIndex",
            "localizations/[]/source/valueIndex",
            "objectives/[]/id",
            "objectives/[]/parent/valueIndex",
            "objectives/[]/source/valueIndex",
            "modifiers/[]/source/valueIndex",
            "modifiers/[]/kind",
            "owner/source/valueIndex",
            "owner/className/value",
        ],
    )
}

fn check_pools(routes: &mut Routes<'_>, context: &Value) -> Result {
    let schema = routes.schema;
    routes.take("/haulingOrders")?;
    source::check_paths(
        schema,
        context,
        &[
            "haulingOrders/[]/property/valueIndex",
            "haulingOrders/[]/requirements",
            "haulingOrders/[]/source",
            "haulingOrders/[]/variable",
        ],
    )?;
    source::check_paths(
        schema,
        context,
        &[
            "poolBindings/[]/registration/valueIndex",
            "poolBindings/[]/level",
            "poolBindings/[]/token",
            "poolBindings/[]/variable",
            "spawnPools/[]/source/valueIndex",
        ],
    )?;
    let result = schema_navigation::schema_from(schema, context, "spawnPools/[]/result")?;
    for (released, kind) in [
        ("/entitySpawns", "entities"),
        ("/npcSpawns", "npcs"),
        ("/shipSpawns", "ships"),
    ] {
        routes.take(released)?;
        source::check_paths(
            schema,
            source::variant(result, "type", kind)?,
            &["pool/value", "empty"],
        )?;
    }
    routes.take("/locationQueries")?;
    source::check_paths(
        schema,
        source::variant(result, "type", "location")?,
        &["query/value"],
    )?;
    source::check_paths(
        schema,
        source::variant(result, "type", "unavailable")?,
        &["identifier"],
    )
}

fn check_input_binding(schema: &Value, section: &Value) -> Result {
    let declaration = schema_navigation::schema_from(schema, section, "declaration")?;
    source::variant(declaration, "state", "absent")?;
    let present = source::variant(declaration, "state", "present")?;
    let field = schema_navigation::schema_from(schema, present, "field")?;
    source::check_paths(
        schema,
        source::variant(field, "type", "root")?,
        &["rootFieldIndex"],
    )?;
    source::check_paths(
        schema,
        source::variant(field, "type", "field")?,
        &["parent/valueIndex", "fieldIndex"],
    )?;
    source::check_paths(schema, section, &["selectedStruct/valueIndex"])?;
    Ok(())
}
