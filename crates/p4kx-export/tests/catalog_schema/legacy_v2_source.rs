// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Shared schema checks for typed destinations, discriminated branches and source arenas.

use serde_json::Value;

use super::Result;
use crate::schema_navigation;

pub(super) fn typed(schema: &Value, path: &str, definition: &str) -> Result {
    let expected = schema
        .pointer(&format!("/$defs/{definition}"))
        .ok_or_else(|| format!("missing {definition}"))?;
    let actual = schema_navigation::schema_at(schema, path)?;
    assert_eq!(actual, expected, "{path} uses {definition}");
    Ok(())
}

pub(super) fn variant<'a>(union: &'a Value, tag: &str, name: &str) -> Result<&'a Value> {
    let branches = union
        .get("oneOf")
        .and_then(Value::as_array)
        .ok_or("tagged alternatives")?;
    let selector = format!("/properties/{tag}/const");
    let mut matches = branches
        .iter()
        .filter(|branch| branch.pointer(&selector).and_then(Value::as_str) == Some(name));
    let found = matches
        .next()
        .ok_or_else(|| format!("missing {tag} {name}"))?;
    assert!(matches.next().is_none(), "ambiguous {tag} {name}");
    Ok(found)
}

pub(super) fn check_paths(schema: &Value, node: &Value, paths: &[&str]) -> Result {
    for path in paths {
        schema_navigation::schema_from(schema, node, path)?;
    }
    Ok(())
}

pub(super) fn arena<'a>(schema: &'a Value, node: &'a Value, roots: &str) -> Result<&'a Value> {
    let fields = schema_navigation::schema_from(schema, node, &format!("{roots}/[]"))?;
    check_paths(schema, fields, &["name/value", "value/valueIndex"])?;
    let payload = schema_navigation::schema_from(schema, node, "values/[]/value/value")?;
    let structure = variant(payload, "type", "struct")?;
    check_paths(schema, structure, &["sourceType/value"])?;
    let nested = schema_navigation::schema_from(schema, structure, "fields/[]")?;
    for member in ["name", "declaration", "value"] {
        assert_eq!(
            schema_navigation::schema_from(schema, nested, member)?,
            schema_navigation::schema_from(schema, fields, member)?,
            "shared source field {member}"
        );
    }
    let array = variant(payload, "type", "array")?;
    check_paths(schema, array, &["elements/[]/valueIndex"])?;
    Ok(payload)
}

pub(super) fn mission_declarations(schema: &Value, owner: &Value, kind: &str) -> Result {
    for (family, values) in [
        ("missionProperties", "properties"),
        ("missionFlows", "triggers"),
    ] {
        let link = schema_navigation::schema_from(schema, owner, &format!("{family}/[]"))?;
        let row =
            schema_navigation::schema_at(schema, &format!("/configurations/{family}/rows/[]"))?;
        for key in ["owner", "declarationIndex"] {
            assert_eq!(
                schema_navigation::schema_from(schema, link, key)?,
                schema_navigation::schema_from(schema, row, key)?,
                "{family} {key}"
            );
        }
        let owners = schema_navigation::schema_from(schema, link, "owner")?;
        let physical = variant(owners, "type", kind)?;
        check_paths(schema, physical, &["inputRef", "recordGuid", "recordIndex"])?;
        if family == "missionProperties" {
            for node in [link, row] {
                check_paths(schema, node, &["ownerObjective/valueIndex"])?;
            }
        }
        check_paths(
            schema,
            row,
            &["selection", &format!("{values}/[]/valueIndex")],
        )?;
    }
    Ok(())
}
