// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use super::{TestResult, visit_catalog_members};

const MAP: &str = include_str!("../../../../docs/catalog-v3-data-map.md");

fn documented_paths(markdown: &str) -> TestResult<BTreeSet<&str>> {
    let mut paths = BTreeSet::new();
    let mut in_table = false;
    for (index, line) in markdown.lines().enumerate() {
        let Some(row) = line.trim().strip_prefix('|') else {
            in_table = false;
            continue;
        };
        let Some(cell) = row.split('|').nth(1).map(str::trim) else {
            continue;
        };
        if cell == "Catalog paths" {
            in_table = true;
            continue;
        }
        if !in_table || cell == "---" {
            continue;
        }
        for token in cell.split(',').map(str::trim) {
            let path = token
                .strip_prefix('`')
                .and_then(|value| value.strip_suffix('`'))
                .filter(|value| value.starts_with('/'))
                .ok_or_else(|| format!("invalid catalog path {token:?} on line {}", index + 1))?;
            paths.insert(path);
        }
    }
    Ok(paths)
}

#[test]
fn family_map_matches_the_catalog_schema() -> TestResult {
    let mut stale = documented_paths(MAP)?;
    let mut missing = Vec::new();
    visit_catalog_members(&p4kx_export::catalog_schema(), |path, _| {
        if !stale.remove(path.as_str()) {
            missing.push(path);
        }
        Ok(())
    })?;
    assert!(
        missing.is_empty() && stale.is_empty(),
        "catalog family map drift, missing {missing:?}, stale {stale:?}"
    );
    Ok(())
}

#[test]
fn only_the_catalog_paths_column_declares_locations() -> TestResult {
    let sample = "\
| Family | Catalog paths | Example |
| --- | --- | --- |
| `/legacy` | `/shops`, `/definitions/shopInventories` | `/sourceName` |
| Another use | `/shops` | |

| Plan | Proposed | Notes |
| --- | --- | --- |
| Example | `/draft` | |";
    assert_eq!(
        documented_paths(sample)?,
        BTreeSet::from(["/shops", "/definitions/shopInventories"]),
        "shared families appear once and descriptive cells carry no path claims"
    );
    assert!(
        documented_paths(&sample.replace("`/shops`", "D.shops")).is_err(),
        "ambiguous shorthand in the path column must fail"
    );
    Ok(())
}
