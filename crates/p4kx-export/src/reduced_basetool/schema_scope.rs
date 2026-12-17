// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::{Map, Value, json};

use super::super::selected_tables::{Selection, is_staged_dataset};
use super::super::{
    ammo_containers, location_inventories, mining_lasers, missile_tables, mission_localities,
    resource_containers,
};
use super::{CONNECTIONS, closed_object, plan};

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

/// Couples table presence to the ordered scope and coverage for each wire profile.
pub(super) fn profiles() -> Value {
    let previous: Vec<_> = plan::SELECTION
        .into_iter()
        .filter(|path| !ADDITIONS.contains(path))
        .collect();
    let initial: Vec<_> = previous
        .iter()
        .copied()
        .filter(|path| *path != location_inventories::PATH)
        .collect();
    json!({"oneOf": [
        manifests(&plan::SELECTION),
        manifests(&previous),
        manifests(&initial)
    ]})
}

const ADDITIONS: [&str; 6] = [
    ammo_containers::PATH,
    mining_lasers::PATH,
    missile_tables::EXPLOSIVES,
    missile_tables::CONFIGS,
    resource_containers::PATH,
    mission_localities::PATH,
];

fn versioned() -> impl Iterator<Item = &'static str> {
    ADDITIONS.into_iter().chain([location_inventories::PATH])
}

pub(super) fn optional(section: &str, name: &str) -> bool {
    versioned().any(|path| path.split_once('.') == Some((section, name)))
}

fn presence(path: &str, paths: &[&str]) -> Value {
    let present = path.rsplit('.').fold(
        json!(true),
        |nested, key| json!({"required": [key], "properties": {(key): nested}}),
    );
    if paths.contains(&path) {
        present
    } else {
        json!({"not": present})
    }
}

fn manifests(paths: &[&'static str]) -> Value {
    let tables: Vec<_> = versioned().map(|path| presence(path, paths)).collect();
    let current = paths == plan::SELECTION;
    let coverage: Vec<_> = paths
        .iter()
        .copied()
        .filter(|path| is_staged_dataset(path))
        .map(|path| {
            let selection = if !current && path == "loadouts" {
                json!("shipAndVehicleRoots")
            } else {
                json!(Selection::for_path(path))
            };
            let mut fields = Map::from_iter([
                ("path".to_owned(), json!({"const": path})),
                ("selection".to_owned(), json!({"const": selection})),
            ]);
            if path == CONNECTIONS {
                fields.insert("rows".to_owned(), json!({"const": 0}));
            }
            json!({"properties": fields})
        })
        .collect();
    json!({"allOf": tables, "properties": {
        "exportHealth": {"properties": {"scope": {"const": paths}}},
        "completeness": {
            "minItems": coverage.len(),
            "prefixItems": coverage,
            "items": false
        }
    }})
}
