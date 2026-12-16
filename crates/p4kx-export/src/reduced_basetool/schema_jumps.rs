// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::{Map, Value, json};

use super::{CONNECTIONS, ENDPOINTS, TABLE};

pub(super) const DIAGNOSTIC: &str = "BasetoolJumpSourceDiagnostic";
const PATHS: &str = "missingContainerPaths";
const INVALID_PATH: &str = r"[\u0000-\u001f\u007f-\u009f:*?<>|]|(?:^|[/\\])\.{0,2}(?:$|[/\\])";

pub(super) fn diagnostic() -> Value {
    super::closed_object_except(
        [
            ("kind", json!({"const": "verifiedMissingContainerTargets"})),
            ("occurrences", json!({"type": "integer", "minimum": 1})),
            (
                PATHS,
                json!({
                    "type": "array",
                    "minItems": 1,
                    "description": "Original relative Archive paths in byte order, one per missing occurrence including repeats.",
                    "items": {"type": "string", "minLength": 1, "not": {"pattern": INVALID_PATH}}
                }),
            ),
        ],
        |name| name == PATHS,
    )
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
    require_pair(catalog, &json!({"required": ["diagnostic"]}));
    require_pair(
        &mut catalog["then"],
        &json!({"properties": {"diagnostic": {"required": [PATHS]}}}),
    );
}

fn require_pair(schema: &mut Value, condition: &Value) {
    // The enclosing catalog requires every section and table along this path.
    let at = |path: &str| {
        path.split('.').rev().fold(
            condition.clone(),
            |nested, key| json!({"properties": {(key): nested}}),
        )
    };
    let connections = at(CONNECTIONS);
    schema["if"] = at(ENDPOINTS);
    schema["else"] = json!({"not": connections});
    schema["then"] = connections;
}
