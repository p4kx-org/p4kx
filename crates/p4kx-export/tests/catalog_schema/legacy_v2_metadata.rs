// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Compare released metadata at its original paths in both catalog envelopes.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::Result;
use crate::legacy_v2_inventory;

#[test]
fn both_profiles_preserve_released_metadata_except_the_version_increment() -> Result {
    let released = expected_metadata()?;
    {
        let full = p4kx_export::catalog_schema();
        compare_metadata(&released, &full, &full)?;
    }
    let markers = p4kx_export::catalog_marker_schema();
    compare_metadata(&released, &markers, &markers["properties"]["catalog"])
}

fn expected_metadata() -> Result<Value> {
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

fn compare_metadata(released: &Value, current: &Value, root: &Value) -> Result {
    let comparison = MetadataComparison { released, current };
    for name in ["schemaVersion", "source", "completeness"] {
        comparison.field(released, root, name, name)?;
    }
    Ok(())
}

struct MetadataComparison<'schema> {
    released: &'schema Value,
    current: &'schema Value,
}

impl MetadataComparison<'_> {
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
            .ok_or_else(|| format!("missing released metadata field {path}"))?;
        let after = new["properties"]
            .get(name)
            .ok_or_else(|| format!("missing current metadata field {path}"))?;
        self.node(before, after, path)
    }

    fn node(&self, old: &Value, new: &Value, path: &str) -> Result {
        if rules(old)? != rules(new)? {
            return Err(format!("metadata constraints changed at {path}").into());
        }
        if let Some(reference) = old["$ref"].as_str() {
            let pointer = reference
                .strip_prefix('#')
                .ok_or("local metadata reference")?;
            self.node(
                self.released
                    .pointer(pointer)
                    .ok_or("released metadata definition")?,
                self.current
                    .pointer(pointer)
                    .ok_or("current metadata definition")?,
                path,
            )?;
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
    let fields = node
        .as_object()
        .ok_or("expected a metadata schema object")?;
    Ok(fields
        .iter()
        .filter(|(name, _)| {
            !matches!(
                name.as_str(),
                "description" | "properties" | "required" | "anyOf" | "oneOf"
            )
        })
        .map(|(key, value)| (key.as_str(), value))
        .collect())
}

#[test]
fn metadata_comparison_rejects_changed_versions_shapes_and_optional_fields() -> Result {
    let expected = expected_metadata()?;
    let mut actual = p4kx_export::catalog_schema();
    for (pointer, replacement) in [
        ("/properties/schemaVersion/const", json!(2)),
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
        let original = std::mem::replace(
            actual.pointer_mut(pointer).ok_or("metadata test path")?,
            replacement,
        );
        assert!(
            compare_metadata(&expected, &actual, &actual).is_err(),
            "accepted metadata loss at {pointer}"
        );
        *actual
            .pointer_mut(pointer)
            .ok_or("restore metadata test path")? = original;
    }
    Ok(())
}
