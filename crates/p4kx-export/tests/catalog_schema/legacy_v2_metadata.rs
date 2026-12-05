// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Compare released fields that retain their paths in both catalog envelopes.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::Result;
use crate::legacy_v2_inventory;

#[test]
fn both_profiles_keep_the_released_fields_at_unchanged_paths() -> Result {
    let released = expected_schema()?;
    {
        let full = p4kx_export::catalog_schema();
        compare_retained_fields(&released, &full, &full)?;
    }
    let markers = p4kx_export::catalog_marker_schema();
    compare_retained_fields(&released, &markers, &markers["properties"]["catalog"])
}

fn expected_schema() -> Result<Value> {
    let mut released = legacy_v2_inventory::released_schema()?;
    let version = released
        .pointer_mut("/properties/schemaVersion/const")
        .ok_or("released catalog version")?;
    assert_eq!(
        *version, 2,
        "the migration starts at the released v2 version"
    );
    *version = json!(3);
    Ok(released)
}

fn compare_retained_fields(released: &Value, current: &Value, root: &Value) -> Result {
    let comparison = Comparison { released, current };
    for name in [
        "schemaVersion",
        "source",
        "completeness",
        "contractEntitySpawns",
        "contractShipSpawns",
        "paints",
        "shipStoreSlugs",
        "harvestableLocations",
        "subHarvestableMultiConfigs",
    ] {
        comparison.field(released, root, name, name)?;
    }
    Ok(())
}

struct Comparison<'schema> {
    released: &'schema Value,
    current: &'schema Value,
}

impl Comparison<'_> {
    fn field(&self, old: &Value, new: &Value, name: &str, path: &str) -> Result {
        let required = |parent: &Value| {
            parent["required"]
                .as_array()
                .is_some_and(|fields| fields.iter().any(|field| field == name))
        };
        if required(old) != required(new) {
            return Err(format!("required status changed at {path}").into());
        }
        let before = old["properties"]
            .get(name)
            .ok_or_else(|| format!("missing released field {path}"))?;
        let after = new["properties"]
            .get(name)
            .ok_or_else(|| format!("missing current field {path}"))?;
        self.node(before, after, path)
    }

    fn node(&self, old: &Value, new: &Value, path: &str) -> Result {
        if rules(old)? != rules(new)? {
            return Err(format!("constraints changed at {path}").into());
        }
        if let Some(reference) = old["$ref"].as_str() {
            let pointer = reference.strip_prefix('#').ok_or("local reference")?;
            self.node(
                self.released
                    .pointer(pointer)
                    .ok_or("released definition")?,
                self.current.pointer(pointer).ok_or("current definition")?,
                path,
            )?;
        }
        match (old.get("items"), new.get("items")) {
            (Some(before), Some(after)) => self.node(before, after, &format!("{path}[]"))?,
            (None, None) => {}
            _ => return Err(format!("changed item schema at {path}").into()),
        }
        if let Some(fields) = old["properties"].as_object() {
            for name in fields.keys() {
                self.field(old, new, name, &format!("{path}.{name}"))?;
            }
        }
        for keyword in ["anyOf", "oneOf"] {
            let before = old.get(keyword).and_then(Value::as_array);
            let after = new.get(keyword).and_then(Value::as_array);
            if before.map(Vec::len) != after.map(Vec::len) {
                return Err(format!("{keyword} branches changed at {path}").into());
            }
            if let (Some(before), Some(after)) = (before, after) {
                for (index, (left, right)) in before.iter().zip(after).enumerate() {
                    self.node(left, right, &format!("{path}/{keyword}/{index}"))?;
                }
            }
        }
        Ok(())
    }
}

fn rules(node: &Value) -> Result<BTreeMap<&str, &Value>> {
    let fields = node.as_object().ok_or("expected a schema object")?;
    Ok(fields
        .iter()
        .filter(|(name, _)| {
            !matches!(
                name.as_str(),
                "description" | "properties" | "required" | "items" | "anyOf" | "oneOf"
            )
        })
        .map(|(key, value)| (key.as_str(), value))
        .collect())
}

#[test]
fn retained_field_check_rejects_changed_versions_shapes_and_optional_fields() -> Result {
    let expected = expected_schema()?;
    let mut actual = p4kx_export::catalog_schema();
    for (pointer, replacement) in [
        ("/properties/schemaVersion/const", json!(2)),
        (
            "/$defs/Paint/properties/shipGuids/items",
            json!({"type":"integer"}),
        ),
        ("/$defs/ShipStoreSlug/properties/rsiId/minimum", json!(1)),
        (
            "/$defs/Source/properties/build/anyOf/1/type",
            json!("string"),
        ),
        ("/$defs/BuildSource/required", json!([])),
        ("/$defs/Completeness/properties/contracts", Value::Null),
        (
            "/$defs/KindCompleteness/oneOf/1/properties/filter/type",
            json!("integer"),
        ),
    ] {
        let original =
            std::mem::replace(actual.pointer_mut(pointer).ok_or("test path")?, replacement);
        assert!(
            compare_retained_fields(&expected, &actual, &actual).is_err(),
            "accepted field loss at {pointer}"
        );
        *actual.pointer_mut(pointer).ok_or("restore test path")? = original;
    }
    Ok(())
}
