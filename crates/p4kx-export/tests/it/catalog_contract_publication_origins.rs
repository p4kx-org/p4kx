// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_export::catalog_queries::ContractSnapshot;
use serde_json::Value;

use super::super::markers;
use super::TestResult;
use crate::health_origin_assertions as proof;

pub(super) fn verify(
    snapshot: &ContractSnapshot<'_>,
    catalog: &Value,
    outside: u32,
    selected: u32,
) -> TestResult {
    let texts = serde_json::to_value(&snapshot.game_texts)?;
    let ids = texts
        .as_array()
        .ok_or("the SDK text rows")?
        .iter()
        .map(|row| {
            row.pointer("/id/value")
                .and_then(Value::as_str)
                .ok_or("published text ID")
        })
        .collect::<Result<BTreeSet<_>, _>>()?;
    let sources = OutsideTexts {
        ids,
        outside,
        selected,
    };
    for (path, rows) in [
        (
            "/missionPropertySets",
            serde_json::to_value(&snapshot.mission_property_sets)?,
        ),
        (
            "/contractNpcSpawns",
            serde_json::to_value(&snapshot.npc_spawns)?,
        ),
    ] {
        for row in matching_rows(catalog, path, &rows)? {
            verify_original_cells(catalog, row, Some(&sources))?;
        }
    }
    for (path, rows) in [
        (
            "/projections/contracts/rows",
            serde_json::to_value(&snapshot.rows)?,
        ),
        (
            "/projections/missionTitles/rows",
            serde_json::to_value(&snapshot.mission_titles)?,
        ),
        ("/texts/gameTexts", texts),
    ] {
        for row in matching_rows(catalog, path, &rows)? {
            verify_original_cells(catalog, row, None)?;
        }
    }
    Ok(())
}

fn matching_rows<'catalog>(
    catalog: &'catalog Value,
    path: &str,
    scoped: &Value,
) -> TestResult<Vec<&'catalog Value>> {
    let full = proof::rows(catalog, path)?;
    let projected = full.iter().map(markers).collect::<TestResult<Vec<_>>>()?;
    scoped
        .as_array()
        .ok_or("the scoped typed rows")?
        .iter()
        .map(|row| {
            let mut matching = full
                .iter()
                .zip(&projected)
                .filter(|(_, marker)| *marker == row)
                .map(|(full_row, _)| full_row);
            let original = matching
                .next()
                .ok_or_else(|| format!("no canonical Full row matches the SDK at {path}"))?;
            assert!(
                matching.next().is_none(),
                "each selected SDK row identifies one Full row at {path}"
            );
            Ok(original)
        })
        .collect()
}

struct OutsideTexts<'cell> {
    ids: BTreeSet<&'cell str>,
    outside: u32,
    selected: u32,
}

fn verify_original_cells(
    catalog: &Value,
    row: &Value,
    scope: Option<&OutsideTexts<'_>>,
) -> TestResult {
    if row.get("sourceUsesRefs").is_some() {
        let uses = proof::uses(catalog, row)?;
        for used in &uses {
            proof::source(catalog, used)?;
        }
        if let Some(scope) = scope
            && row
                .get("value")
                .and_then(Value::as_str)
                .is_some_and(|id| scope.ids.contains(id))
        {
            assert!(
                uses.iter().any(|used| cites_owner(used, scope.outside)),
                "the canonical text cites the earlier outside owner"
            );
            assert!(
                uses.iter().all(|used| !cites_owner(used, scope.selected)),
                "the later selected alias leaves the canonical text occurrence with its original owner"
            );
        }
    }
    match row {
        Value::Array(values) => {
            for value in values {
                verify_original_cells(catalog, value, scope)?;
            }
        }
        Value::Object(object) => {
            for value in object.values() {
                verify_original_cells(catalog, value, scope)?;
            }
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn cites_owner(used: &Value, owner: u32) -> bool {
    match used.pointer("/location/type").and_then(Value::as_str) {
        Some("subresource") => {
            used.pointer("/location/namespace").and_then(Value::as_str) == Some("dataforgeValue")
                && used
                    .pointer("/location/indices/0")
                    .and_then(Value::as_str)
                    .and_then(|index| index.parse::<u32>().ok())
                    == Some(owner)
        }
        Some("dataForge") => {
            used.pointer("/location/recordIndex")
                .and_then(Value::as_u64)
                == Some(u64::from(owner))
        }
        _ => false,
    }
}
