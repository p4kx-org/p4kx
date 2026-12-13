// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::{Map, Value, json};

use super::super::selected_tables::{Selection, is_staged_dataset};
use super::{CONNECTIONS, closed_object, location_inventories, plan};

pub(super) fn health() -> Value {
    closed_object([
        ("status", json!({"const": "complete"})),
        ("scope", json!({"type": "array"})),
    ])
}

pub(super) fn completeness() -> Value {
    let entry = closed_object([
        ("path", json!({"type": "string"})),
        ("rows", json!({"type": "integer", "minimum": 0})),
        ("selection", json!({"type": "string"})),
    ]);
    json!({"type": "array", "items": entry})
}

/// The presence of the table selects both ordered manifests, even for an empty table.
pub(super) fn for_inventories(section: &str, dataset: &str) -> Value {
    let without: Vec<_> = plan::SELECTION
        .into_iter()
        .filter(|path| *path != location_inventories::PATH)
        .collect();
    json!({
        "if": {"properties": {(section): {"required": [dataset]}}},
        "then": manifests(&plan::SELECTION),
        "else": manifests(&without)
    })
}

fn manifests(paths: &[&'static str]) -> Value {
    let coverage: Vec<_> = paths
        .iter()
        .copied()
        .filter(|path| is_staged_dataset(path))
        .map(|path| {
            let mut fields = Map::from_iter([
                ("path".to_owned(), json!({"const": path})),
                (
                    "selection".to_owned(),
                    json!({"const": Selection::for_path(path)}),
                ),
            ]);
            if path == CONNECTIONS {
                fields.insert("rows".to_owned(), json!({"const": 0}));
            }
            json!({"properties": fields})
        })
        .collect();
    json!({"properties": {
        "exportHealth": {"properties": {"scope": {"const": paths}}},
        "completeness": {
            "minItems": coverage.len(),
            "prefixItems": coverage,
            "items": false
        }
    }})
}
