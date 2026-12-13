// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Verify shared mission meanings, property links, vocabulary domains and hauling references.

use serde_json::Value;

use super::{Result, source};
use crate::{legacy_v2_inventory, schema_navigation};

#[test]
fn released_mission_vocabularies_have_contextual_destinations() -> Result {
    let old = legacy_v2_inventory::released_schema()?;
    let schema = p4kx_export::catalog_schema();
    let row = schema_navigation::schema_at(&schema, super::TEMPLATE)?;
    let vocabulary = schema_navigation::schema_from(&schema, row, "vocabularies/[]/meaning/value")?;
    for (tag, kind) in [
        ("objectiveState", "ObjectiveState"),
        ("objectiveCategory", "ObjectiveCategory"),
        ("commsTiming", "CommsTiming"),
        ("endReason", "EndReason"),
        ("reaction", "Reaction"),
        ("licenseType", "LicenseType"),
        ("month", "Month"),
        ("repeatType", "RepeatType"),
    ] {
        let branch = source::variant(vocabulary, "type", tag)?;
        assert_eq!(
            schema_navigation::schema_from(&schema, branch, "value")?,
            super::definition(&schema, kind)?,
            "{tag} meaning"
        );
        super::keep_labels(&old, &schema, kind)?;
    }
    for (path, kind) in [
        ("properties/[]/kind", "PropertyKind"),
        ("poolBindings/[]/level", "SpawnLevel"),
        ("haulingOrders/[]/source", "HaulingSource"),
        (
            "haulingOrders/[]/requirements/[]/options/[]/[]/kind",
            "HaulingItemKind",
        ),
    ] {
        assert_eq!(
            schema_navigation::schema_from(&schema, row, path)?,
            super::definition(&schema, kind)?,
            "{path} meaning"
        );
        super::keep_labels(&old, &schema, kind)?;
    }
    source::check_paths(
        &schema,
        row,
        &[
            "vocabularies/[]/source/valueIndex",
            "haulingOrders/[]/requirements/[]/options/[]/[]/source/valueIndex",
            "haulingTargetBindings/[]/order/valueIndex",
            "haulingTargetBindings/[]/pickUpTargetTypes/valueIndex",
            "haulingTargetBindings/[]/dropOffTargetTypes/valueIndex",
        ],
    )
}

#[test]
fn released_modifier_and_property_discriminators_have_meanings() -> Result {
    let old = legacy_v2_inventory::released_schema()?;
    let schema = p4kx_export::catalog_schema();
    let row = schema_navigation::schema_at(&schema, super::TEMPLATE)?;
    for (kind, tag, path) in [
        ("TemplateModifier", "modifier", "modifiers/[]/kind/value"),
        ("PropertyValue", "type", "properties/[]/valueKind"),
        ("PropertyValue", "type", "valueMeanings/[]/kind/value"),
    ] {
        let meanings = schema_navigation::schema_from(&schema, row, path)?
            .get("enum")
            .and_then(Value::as_array)
            .ok_or("recognized meanings")?;
        for label in super::alternatives(super::definition(&old, kind)?, tag)? {
            assert!(
                meanings.iter().any(|value| value.as_str() == Some(label)),
                "{path} recognizes {label}"
            );
        }
    }
    source::check_paths(
        &schema,
        row,
        &[
            "modifiers/[]/kioskTerms/[]/valueIndex",
            "valueMeanings/[]/source/valueIndex",
            "valueMeanings/[]/status",
            "properties/[]/source/valueIndex",
            "properties/[]/naming/valueIndex",
            "properties/[]/objective/valueIndex",
            "properties/[]/variable",
            "properties/[]/token",
            "properties/[]/value/valueIndex",
            "properties/[]/contractProperty/valueIndex",
            "properties/[]/linkedOutput/valueIndex",
        ],
    )?;
    check_bindings(&schema, row)?;
    check_dataset_conditions(&old, &schema, row)
}

fn check_bindings(schema: &Value, row: &Value) -> Result {
    for (list, target) in [
        ("propertyBindings", "target"),
        ("objectiveBindings", "target"),
        ("linkedOutputs", "objective"),
        ("linkedOutputs", "variable"),
    ] {
        let binding = schema_navigation::schema_from(schema, row, &format!("{list}/[]"))?;
        source::check_paths(
            schema,
            binding,
            &[
                "caller/valueIndex",
                &format!("{target}/field"),
                &format!("{target}/interpretation"),
            ],
        )?;
    }
    source::check_paths(
        schema,
        row,
        &[
            "propertyBindings/[]/missionPropertyStatus",
            "linkedOutputs/[]/selected",
            "tagPaths/[]/source/valueIndex",
            "tagPaths/[]/interpretation",
            "tagPaths/[]/path/value",
        ],
    )
}

fn check_dataset_conditions(old: &Value, schema: &Value, row: &Value) -> Result {
    let meaning = schema_navigation::schema_from(schema, row, "valueMeanings/[]")?;
    let conditions = schema_navigation::schema_from(schema, meaning, "conditions/[]/kind/value")?;
    let kinds = conditions
        .get("oneOf")
        .and_then(Value::as_array)
        .ok_or("condition meanings")?;
    let contains = |name: &str| {
        kinds
            .iter()
            .any(|entry| entry.get("const").and_then(Value::as_str) == Some(name))
    };
    for name in super::alternatives(super::definition(old, "LocationCondition")?, "condition")? {
        assert_eq!(contains(name), name != "other", "{name} condition meaning");
    }
    assert!(contains("factionIdentity"), "faction identity condition");
    source::check_paths(
        schema,
        meaning,
        &[
            "conditions/[]/source/valueIndex",
            "conditions/[]/specificItems/items",
            "conditions/[]/specificItems/candidates/[]/valueIndex",
            "missionItem/debugForceChosenItem",
            "missionItem/matchConditions",
            "missionItem/minItemsToFind",
            "missionItem/maxItemsToFind",
        ],
    )
}
