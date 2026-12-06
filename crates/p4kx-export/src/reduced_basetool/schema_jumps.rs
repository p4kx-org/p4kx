// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::{Map, Value, json};

use super::{CONNECTIONS, ENDPOINTS, TABLE};

pub(super) const DIAGNOSTIC: &str = "BasetoolJumpSourceDiagnostic";

pub(super) fn diagnostic() -> Value {
    super::closed_object([
        ("kind", json!({"const": "verifiedMissingContainerTargets"})),
        ("occurrences", json!({"type": "integer", "minimum": 1})),
    ])
}

pub(super) fn endpoints() -> Value {
    table(json!({"$ref": TABLE}), super::rows())
}

pub(super) fn connections() -> Value {
    table(
        json!({"const": {"availability": "absent", "rows": []}}),
        json!({"const": []}),
    )
}

fn table(surveyed: Value, observed_rows: Value) -> Value {
    let unavailable = super::closed_object([
        ("availability", json!({"const": "unavailable"})),
        ("rows", observed_rows),
        (
            "diagnostic",
            json!({"$ref": format!("#/$defs/{DIAGNOSTIC}")}),
        ),
    ]);
    let alternatives = Value::Array(vec![surveyed, unavailable]);
    Value::Object(Map::from_iter([("oneOf".to_owned(), alternatives)]))
}

pub(super) fn require_paired_diagnostics(catalog: &mut Value) {
    let connections = has_diagnostic(CONNECTIONS);
    catalog["if"] = has_diagnostic(ENDPOINTS);
    catalog["else"] = json!({"not": connections});
    catalog["then"] = connections;
}

fn has_diagnostic(path: &str) -> Value {
    // The enclosing catalog requires every section and table along this path.
    path.split('.').rev().fold(
        json!({"required": ["diagnostic"]}),
        |nested, key| json!({"properties": {(key): nested}}),
    )
}
