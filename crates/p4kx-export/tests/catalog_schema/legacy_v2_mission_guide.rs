// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Validate the published mission crosswalk against every reachable released shape.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::Result;
use crate::{legacy_v2_inventory, schema_navigation};

const GUIDE: &str = include_str!("../../../../docs/catalog-v2-mission-migration.md");
const TEMPLATE_OWNER: &str = "/definitions/contractTemplates/rows/[]";
const BROKER_NODE: &str = "/definitions/missionBrokerEntries/rows/[]/source/values/[]";
const TEMPLATE_NODE: &str = "/definitions/contractTemplates/rows/[]/source/values/[]";

type Fields = BTreeMap<String, BTreeSet<String>>;

#[test]
fn mission_guide_covers_released_fields_and_uses_existing_entries() -> Result {
    let old = legacy_v2_inventory::released_schema()?;
    let schema = p4kx_export::catalog_schema();
    let expected = released_fields(&old)?;
    let mut documented = Fields::new();
    for line in GUIDE.lines().filter(|line| line.starts_with("| `")) {
        let mut columns = line.split('|').skip(1);
        let shape = code(columns.next().ok_or("shape column")?)?;
        let names = columns.next().ok_or("field column")?;
        let entry = code(columns.next().ok_or("entry column")?)?;
        let rule = columns.next().ok_or("reading rule")?;
        assert!(!rule.trim().is_empty(), "reading rule for {shape}");
        check_entry(&schema, entry)?;
        for name in names.split(',') {
            let field = code(name)?;
            assert!(
                documented
                    .entry(shape.to_owned())
                    .or_default()
                    .insert(field.to_owned()),
                "duplicate guide field {shape}.{field}"
            );
        }
    }
    assert_eq!(
        documented, expected,
        "mission guide includes each released shape and discriminator branch"
    );
    Ok(())
}

fn code(cell: &str) -> Result<&str> {
    cell.trim()
        .strip_prefix('`')
        .and_then(|text| text.strip_suffix('`'))
        .ok_or_else(|| format!("expected inline code in {cell}").into())
}

fn released_fields(old: &Value) -> Result<Fields> {
    let inventory = legacy_v2_inventory::Inventory::collect(old)?;
    let mut fields = Fields::new();
    for address in &inventory.fields {
        if !address.wire.starts_with("/contractTemplates/[]/")
            && !address.wire.starts_with("/missionBrokerEntries/[]/")
        {
            continue;
        }
        let (_, name) = address.wire.rsplit_once('/').ok_or("released member")?;
        let shape = released_shape(old, &address.schema)?;
        fields.entry(shape).or_default().insert(name.to_owned());
    }
    Ok(fields)
}

fn released_shape(old: &Value, path: &str) -> Result<String> {
    let mut node = old;
    let mut shape = String::new();
    let mut segments = path.trim_start_matches('/').split('/');
    while let Some(segment) = segments.next() {
        match segment {
            "$ref" => {
                let name = node
                    .get("$ref")
                    .and_then(Value::as_str)
                    .and_then(|reference| reference.strip_prefix("#/$defs/"))
                    .ok_or("local mission definition")?;
                name.clone_into(&mut shape);
                node = super::definition(old, name)?;
            }
            "oneOf" => {
                let index = segments.next().ok_or("mission branch index")?;
                node = node
                    .pointer(&format!("/oneOf/{index}"))
                    .ok_or("mission branch")?;
                let tag = node
                    .get("properties")
                    .and_then(Value::as_object)
                    .and_then(|props| {
                        props
                            .values()
                            .find_map(|field| field.get("const")?.as_str())
                    })
                    .ok_or_else(|| format!("missing discriminator at {path}"))?;
                shape.push('.');
                shape.push_str(tag);
            }
            key => {
                node = if node.is_array() {
                    node.get(key.parse::<usize>()?)
                } else {
                    node.get(key)
                }
                .ok_or_else(|| format!("missing {key} in {path}"))?;
            }
        }
    }
    Ok(shape)
}

fn check_entry(schema: &Value, entry: &str) -> Result {
    let (prefix, suffix) = entry.split_once('/').unwrap_or((entry, ""));
    let roots: &[&str] = match prefix {
        "D" => &[TEMPLATE_OWNER, super::OWNER],
        "C" => &[super::TEMPLATE, super::CONTEXT],
        "V" => &[TEMPLATE_NODE, BROKER_NODE],
        "T" => &[super::TEMPLATE],
        "B" => &[super::CONTEXT],
        "F" => &["/configurations/missionFlows/rows/[]"],
        "P" => &["/configurations/missionProperties/rows/[]"],
        "G" => &["/texts/gameTexts/[]"],
        _ => return Err(format!("unknown mission entry {entry}").into()),
    };
    for root in roots {
        let owner = schema_navigation::schema_at(schema, root)?;
        if !suffix.is_empty() {
            schema_navigation::schema_from(schema, owner, suffix)?;
        }
    }
    Ok(())
}
