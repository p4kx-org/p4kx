// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Verify the provider selectors behind the released harvestable links and area modifiers.

use std::collections::BTreeSet;

use serde_json::Value;

use super::Result;
use crate::legacy_v2_inventory::{self, Inventory};
use crate::schema_navigation;

#[path = "legacy_v2_harvest_dismantle.rs"]
mod dismantle;

const PROVIDERS: &str = "/harvestableProviderPresets/[]";
const TAG: &str = "geometries/value/[]/value/tag/value/guid/value";

#[test]
fn provider_fields_preserve_preset_selectors_and_physical_slots() -> Result {
    let inventory = Inventory::collect(&legacy_v2_inventory::released_schema()?)?;
    let mut remaining = super::family_fields(&inventory, "harvestableProviderPresets")?;
    let schema = p4kx_export::catalog_schema();
    headers(&schema, &mut remaining, PROVIDERS)?;
    for field in ["groups", "areas"] {
        route(
            &schema,
            &mut remaining,
            &format!("/{field}"),
            &format!("{PROVIDERS}/{field}/value/[]/value"),
        )?;
    }
    group_fields(&schema, &mut remaining)?;
    area_fields(&schema, &mut remaining)?;
    assert!(
        remaining.is_empty(),
        "unmapped provider fields {remaining:?}"
    );
    Ok(())
}

fn headers(schema: &Value, remaining: &mut BTreeSet<&str>, root: &str) -> Result {
    for &old in super::HEADER {
        route(schema, remaining, old, &format!("{root}{old}/value"))?;
    }
    Ok(())
}

fn route(schema: &Value, remaining: &mut BTreeSet<&str>, old: &str, target: &str) -> Result {
    claim(remaining, old)?;
    schema_navigation::schema_at(schema, target)
        .map_err(|error| format!("{old} -> {target}: {error}"))?;
    Ok(())
}

fn claim(remaining: &mut BTreeSet<&str>, old: &str) -> Result {
    if !remaining.remove(old) {
        return Err(format!("unknown or duplicate released field {old}").into());
    }
    Ok(())
}

fn group_fields(schema: &Value, remaining: &mut BTreeSet<&str>) -> Result {
    let group = format!("{PROVIDERS}/groups/value/[]/value");
    for field in ["groupName", "groupProbability", "harvestables"] {
        route(
            schema,
            remaining,
            &format!("/groups/[]/{field}"),
            &format!("{group}/{field}/value"),
        )?;
    }
    let element = format!("{group}/harvestables/value/[]/value");
    for (old, target) in [
        ("clusteringGuid", "clustering/value/guid/value"),
        ("setupGuid", "harvestableSetup/value/guid/value"),
        ("geometryTagGuids", TAG),
        ("relativeProbability", "relativeProbability/value"),
        ("harvestable", "spawn"),
        ("harvestable/presetGuid", "harvestable/value/guid/value"),
        ("harvestable/presetClassName", "spawn/presetClassName/value"),
        ("harvestable/entityGuid", "spawn/entity/value/guid/value"),
        (
            "harvestable/mineableCompositionGuid",
            "spawn/entity/value/miningParams/value/composition/value/guid/value",
        ),
        (
            "harvestable/miningGlobalParamsGuid",
            "spawn/entity/value/miningParams/value/globalParams/value/guid/value",
        ),
    ] {
        route(
            schema,
            remaining,
            &format!("/groups/[]/harvestables/[]/{old}"),
            &format!("{element}/{target}"),
        )?;
    }
    for selector in [
        "harvestableEntityClass/value/guid/value",
        "spawn/presetEntityClass/value/guid/value",
        "spawn/entitySelection/value",
        "spawn/entity/value/recordIndex/value",
        "spawn/entity/value/miningParams/value/componentIndex/value",
    ] {
        schema_navigation::schema_at(schema, &format!("{element}/{selector}"))?;
    }
    Ok(())
}

fn area_fields(schema: &Value, remaining: &mut BTreeSet<&str>) -> Result {
    let area = format!("{PROVIDERS}/areas/value/[]/value");
    for (old, target) in [
        ("name", "name/value"),
        ("globalModifier", "globalModifier/value"),
        (
            "objectPresetPaths",
            "areaType/value/objectPresetPaths/value/[]/value",
        ),
        ("modifiers", "modifiers/value"),
        (
            "modifiers/[]/geometryTagGuids",
            &format!("modifiers/value/[]/value/{TAG}"),
        ),
        (
            "modifiers/[]/modifier",
            "modifiers/value/[]/value/modifier/value",
        ),
    ] {
        route(
            schema,
            remaining,
            &format!("/areas/[]/{old}"),
            &format!("{area}/{target}"),
        )?;
    }
    let pointer = format!("{area}/modifiers/value/[]/value/harvestableElement/value");
    let target = schema_navigation::schema_at(schema, &pointer)?;
    let instance = target
        .get("oneOf")
        .and_then(Value::as_array)
        .ok_or("modifier pointer alternatives")?
        .iter()
        .find(|branch| {
            branch
                .pointer("/properties/type/const")
                .and_then(Value::as_str)
                == Some("instance")
        })
        .ok_or("instance modifier pointer")?;
    let slot = schema_navigation::schema_from(schema, instance, "reference/providerSlot/value")?;
    for field in ["groupIndex", "harvestableIndex"] {
        claim(remaining, &format!("/areas/[]/modifiers/[]/{field}"))?;
        let index = schema_navigation::schema_from(schema, slot, &format!("{field}/value"))?;
        assert_eq!(
            index.get("format").and_then(Value::as_str),
            Some("uint32"),
            "physical {field}"
        );
    }
    Ok(())
}
