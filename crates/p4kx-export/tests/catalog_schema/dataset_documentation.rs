// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use serde_json::Value;

use super::super::schema_navigation::schema_at;
use super::{TestResult, visit_catalog_members};

const GUIDE: &str = include_str!("../../../../docs/catalog.md");

fn index_paths(guide: &str) -> TestResult<Vec<String>> {
    let mut lines = guide.lines();
    lines
        .find(|line| *line == "## Shape")
        .ok_or("missing Shape section")?;
    let mut lines = lines
        .take_while(|line| !line.starts_with("## "))
        .skip_while(|line| *line != "| Field | Meaning |");
    lines.next().ok_or("missing Shape table")?;
    lines.next().ok_or("missing table separator")?;
    let mut paths = Vec::new();
    for row in lines.take_while(|line| line.starts_with('|')) {
        let cell = row.split('|').nth(1).ok_or("missing field column")?;
        let mut parts = cell.split('`');
        parts.next();
        let first = paths.len();
        while let Some(field) = parts.next() {
            parts
                .next()
                .ok_or_else(|| format!("unclosed path in {cell}"))?;
            let path = field.strip_suffix(".<kind>").unwrap_or(field);
            paths.push(format!("/{}", path.replace('.', "/")));
        }
        if paths.len() == first {
            return Err(format!("missing field path in {cell}").into());
        }
    }
    Ok(paths)
}

fn indexed_members(schema: &Value) -> TestResult<BTreeSet<String>> {
    let mut members = BTreeSet::new();
    visit_catalog_members(schema, |path, _| {
        if matches!(path.as_str(), "/source" | "/provenance") {
            let fields = schema_at(schema, &path)?["properties"]
                .as_object()
                .ok_or("metadata fields")?;
            members.extend(fields.keys().map(|key| format!("{path}/{key}")));
        } else {
            members.insert(path);
        }
        Ok(())
    })?;
    Ok(members)
}

fn verify_index(schema: &Value, paths: &[String], markers: bool) -> TestResult {
    let mut missing = indexed_members(schema)?;
    for path in paths {
        if markers && path.starts_with("/provenance/") {
            continue;
        }
        schema_at(schema, path)?;
        missing.remove(path);
    }
    if !missing.is_empty() {
        return Err(format!("missing catalog guide entries: {missing:?}").into());
    }
    Ok(())
}

#[test]
fn catalog_guide_indexes_both_formats_and_only_existing_fields() -> TestResult {
    let paths = index_paths(GUIDE)?;
    verify_index(&p4kx_export::catalog_schema(), &paths, false)?;

    let mut envelope = p4kx_export::catalog_marker_schema();
    let mut catalog = envelope["properties"]["catalog"].take();
    catalog["$defs"] = envelope["$defs"].take();
    verify_index(&catalog, &paths, true)
}

#[test]
fn grouped_paths_cannot_hide_missing_or_obsolete_members() -> TestResult {
    let guide = "## Shape\r\n| Field | Meaning |\r\n|---|---|\r\n| `items`, `shops` | Rows |";
    let paths = index_paths(guide)?;
    let mut schema = serde_json::json!({"properties":{"items":{}, "shops":{}}});
    verify_index(&schema, &paths, false)?;
    schema["properties"]["ships"] = serde_json::json!({});
    assert!(verify_index(&schema, &paths, false).is_err());
    let mut stale = paths;
    stale.extend(["/ships".to_owned(), "/shops/missing".to_owned()]);
    assert!(verify_index(&schema, &stale, false).is_err());
    Ok(())
}
