// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Match each released mission-flow branch to its meaning and physical source link.

use serde_json::Value;

use super::{Result, source};
use crate::{legacy_v2_inventory, schema_navigation};

#[test]
fn released_flow_triggers_retain_actions_conditions_and_recursive_edges() -> Result {
    let old = legacy_v2_inventory::released_schema()?;
    let inventory = legacy_v2_inventory::Inventory::collect(&old)?;
    let schema = p4kx_export::catalog_schema();
    let row = schema_navigation::schema_at(&schema, "/configurations/missionFlows/rows/[]")?;
    source::check_paths(
        &schema,
        row,
        &[
            "triggers/[]/valueIndex",
            "referencedFields/[]",
            "selection",
            "declaration",
        ],
    )?;
    for family in ["contractTemplates", "missionBrokerEntries"] {
        let prefix = format!("/{family}/[]/missionFlow/[]/condition");
        let edges: Vec<_> = inventory
            .recursion
            .iter()
            .filter_map(|address| address.wire.strip_prefix(&prefix))
            .collect();
        assert_eq!(
            edges,
            ["/condition", "/conditions/[]", "/conditions/[]"],
            "{family} NOT, AND and OR edges"
        );
        let node = schema_navigation::schema_at(
            &schema,
            &format!("/definitions/{family}/rows/[]/source/values/[]"),
        )?;
        check_trigger(&old, &schema, node)?;
        for (kind, field) in [("FlowAction", "action"), ("FlowCondition", "condition")] {
            let released = super::definition(&old, kind)?;
            let meaning = schema_navigation::schema_from(&schema, node, field)?;
            for tag in super::alternatives(released, "type")? {
                let before = source::variant(released, "type", tag)?;
                let current = source::variant(meaning, "type", tag)?;
                for member in super::keys(before)? {
                    check_member(&schema, current, member)?;
                }
            }
        }
    }
    Ok(())
}

fn check_trigger(old: &Value, schema: &Value, node: &Value) -> Result {
    for field in super::keys(super::definition(old, "FlowTrigger")?)? {
        match field {
            "note" => source::check_paths(
                schema,
                node,
                &["trigger/descriptionField", "trigger/noteInterpretation"],
            )?,
            "condition" | "action" => source::check_paths(
                schema,
                node,
                &[
                    &format!("trigger/{field}/valueIndex"),
                    &format!("trigger/{field}Field"),
                ],
            )?,
            _ => return Err(format!("unmapped trigger member {field}").into()),
        }
    }
    for field in super::keys(super::definition(old, "RandomPhase")?)? {
        match field {
            "objectiveId" => source::check_paths(
                schema,
                node,
                &[
                    "randomPhase/objectiveField",
                    "randomPhase/objective/field",
                    "randomPhase/objective/interpretation",
                ],
            )?,
            "probability" => source::check_paths(
                schema,
                node,
                &[
                    "randomPhase/probabilityField",
                    "randomPhase/probabilityInterpretation",
                ],
            )?,
            _ => return Err(format!("unmapped phase member {field}").into()),
        }
    }
    Ok(())
}

fn check_member(schema: &Value, branch: &Value, member: &str) -> Result {
    match member {
        "type" => Ok(()),
        "toState" | "tokenState" => {
            let state = schema_navigation::schema_from(schema, branch, "state")?;
            let known = source::variant(state, "type", "known")?;
            assert_eq!(
                schema_navigation::schema_from(schema, known, "state")?,
                super::definition(schema, "ObjectiveState")?,
                "known {member}"
            );
            check_field(schema, branch, &format!("{member}Field"))
        }
        "objectiveId" => {
            source::check_paths(
                schema,
                branch,
                &["objective/field", "objective/interpretation"],
            )?;
            check_field(schema, branch, "objectiveTokenField")
        }
        "propertyVariable" => {
            source::check_paths(
                schema,
                branch,
                &["property/field", "property/interpretation"],
            )?;
            check_field(schema, branch, "propertyField")
        }
        "phases" => {
            source::check_paths(schema, branch, &["phases/[]/valueIndex"])?;
            check_field(schema, branch, "missionPhasesField")
        }
        "conditions" => {
            source::check_paths(schema, branch, &["children/[]/valueIndex"])?;
            check_field(schema, branch, "conditionsField")
        }
        "condition" => {
            source::check_paths(schema, branch, &["child/valueIndex"])?;
            check_field(schema, branch, "conditionField")
        }
        _ => Err(format!("unmapped flow member {member}").into()),
    }
}

fn check_field(schema: &Value, branch: &Value, field: &str) -> Result {
    let binding = schema_navigation::schema_from(schema, branch, field)?;
    source::variant(binding, "type", "absent")?;
    source::check_paths(
        schema,
        source::variant(binding, "type", "field")?,
        &["fieldIndex"],
    )
}
