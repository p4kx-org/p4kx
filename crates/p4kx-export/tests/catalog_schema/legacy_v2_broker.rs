// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Check broker owner links, contextual projections and the source carriers for raw groups.

use serde_json::Value;

use super::{Result, source, text_routes};
use crate::{legacy_v2_inventory, schema_navigation};

#[path = "legacy_v2_mission_flow.rs"]
mod flow;
#[path = "legacy_v2_mission_guide.rs"]
mod guide;
#[path = "legacy_v2_mission_terms.rs"]
mod terms;

const OWNER: &str = "/definitions/missionBrokerEntries/rows/[]";
const CONTEXT: &str = "/configurations/missionBrokerEntries/rows/[]";
const TEMPLATE: &str = "/configurations/contractTemplates/rows/[]";

fn definition<'a>(schema: &'a Value, name: &str) -> Result<&'a Value> {
    schema
        .pointer(&format!("/$defs/{name}"))
        .ok_or_else(|| format!("missing {name}").into())
}

fn alternatives<'a>(union: &'a Value, tag: &str) -> Result<Vec<&'a str>> {
    let path = format!("/properties/{tag}/const");
    union
        .get("oneOf")
        .and_then(Value::as_array)
        .ok_or("tagged alternatives")?
        .iter()
        .map(|branch| {
            branch
                .pointer(&path)
                .and_then(Value::as_str)
                .ok_or_else(|| format!("missing {tag}").into())
        })
        .collect()
}

fn keys(node: &Value) -> Result<impl Iterator<Item = &str>> {
    Ok(node
        .get("properties")
        .and_then(Value::as_object)
        .ok_or("object fields")?
        .keys()
        .map(String::as_str))
}

fn keep_labels(old: &Value, current: &Value, name: &str) -> Result {
    let before = definition(old, name)?
        .get("x-values")
        .and_then(Value::as_array)
        .ok_or("released labels")?;
    let after = definition(current, name)?
        .get("x-values")
        .and_then(Value::as_array)
        .ok_or("current labels")?;
    for label in before {
        let value = label.get("value").ok_or("label value")?;
        assert!(
            after.iter().any(|entry| entry.get("value") == Some(value)),
            "{name} preserves {value}"
        );
    }
    Ok(())
}

#[test]
fn broker_configuration_joins_the_physical_owner_and_shared_projections() -> Result {
    let schema = p4kx_export::catalog_schema();
    let owner = schema_navigation::schema_at(&schema, OWNER)?;
    let context = schema_navigation::schema_at(&schema, CONTEXT)?;
    for field in super::HEADER {
        text_routes::check_string(&schema, &format!("{OWNER}{field}/value"))?;
    }
    let arena = schema_navigation::schema_from(&schema, owner, "source")?;
    source::arena(&schema, arena, "roots")?;
    source::mission_declarations(&schema, owner, "missionBrokerEntry")?;
    check_shared_fields(&schema, owner, context)
}

fn check_shared_fields(schema: &Value, owner: &Value, context: &Value) -> Result {
    let broker = schema_navigation::schema_from(schema, context, "broker")?;
    let physical = source::variant(broker, "type", "missionBrokerEntry")?;
    for (key, header) in [
        ("inputRef", "inputRef"),
        ("recordIndex", "recordIndex/value"),
        ("recordGuid", "guid/value"),
    ] {
        assert_eq!(
            schema_navigation::schema_from(schema, physical, key)?,
            schema_navigation::schema_from(schema, owner, header)?,
            "broker join {key}"
        );
    }
    let template = schema_navigation::schema_at(schema, TEMPLATE)?;
    for member in keys(template)?.filter(|key| !matches!(*key, "inputs" | "template")) {
        assert_eq!(
            template.pointer(&format!("/properties/{member}")),
            context.pointer(&format!("/properties/{member}")),
            "shared mission projection {member}"
        );
    }
    Ok(())
}

#[test]
fn broker_standing_operators_and_ordered_reward_amounts_have_routes() -> Result {
    let old = legacy_v2_inventory::released_schema()?;
    let schema = p4kx_export::catalog_schema();
    let terms = format!("{CONTEXT}/standingRequirements/[]");
    let operators = schema_navigation::schema_at(&schema, &format!("{terms}/operator/value"))?
        .get("enum")
        .and_then(Value::as_array)
        .ok_or("standing operators")?;
    for kind in alternatives(definition(&old, "StandingTerm")?, "type")? {
        assert!(
            operators.iter().any(|value| value.as_str() == Some(kind)),
            "standing operator {kind}"
        );
    }
    source::typed(&schema, &format!("{terms}/comparison/value"), "Comparison")?;
    keep_labels(&old, &schema, "Comparison")?;
    let context = schema_navigation::schema_at(&schema, CONTEXT)?;
    source::check_paths(
        &schema,
        context,
        &[
            "standingRequirements/[]/source/valueIndex",
            "reputationResults/[]/source/valueIndex",
            "reputationResults/[]/amounts/[]/source/valueIndex",
        ],
    )?;
    let amount = format!("{CONTEXT}/reputationResults/[]/amounts/[]");
    source::typed(&schema, &format!("{amount}/reward"), "DeclarationBinding")?;
    source::typed(&schema, &format!("{amount}/amount/value"), "ResourceInt64")?;
    let result = schema_navigation::schema_at(&schema, &format!("{CONTEXT}/reputationResults/[]"))?;
    assert!(
        result.pointer("/properties/index").is_none(),
        "result position supplies the released index"
    );
    Ok(())
}
