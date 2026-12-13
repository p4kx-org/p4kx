// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use serde_json::{Value, json};

use super::super::shops::ResolutionDiagnostic;
use crate::catalog_queries::shops::ResolutionStatus;

pub(super) fn resolutions() -> Value {
    let mut generator = SchemaSettings::draft2020_12()
        .for_serialize()
        .into_generator();
    let status = json!({
        "allOf": [ResolutionStatus::json_schema(&mut generator)],
        "not": {"const": ResolutionStatus::Unreadable}
    });
    let row = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["shopKey", "status"],
        "properties": {
            "shopKey": present(json!({"type": "string"})),
            "status": present(status),
            "diagnostic": {"const": ResolutionDiagnostic::NoObservedDeclaration}
        },
        "if": {"properties": {"status": {"properties": {
            "value": {"const": ResolutionStatus::Unscanned}
        }}}},
        "then": {
            "required": ["diagnostic"],
            "if": marker("shopKey", Some(true)),
            "then": marker("status", Some(true)),
            "else": marker("status", None)
        },
        "else": {
            "not": {"required": ["diagnostic"]},
            "allOf": [
                {"if": marker("shopKey", Some(true)), "then": marker("status", Some(true))},
                {"if": marker("status", Some(false)), "then": marker("shopKey", Some(false))}
            ]
        }
    });
    json!({
        "allOf": [
            {"$ref": super::TABLE},
            {"properties": {"rows": {"items": row}}}
        ]
    })
}

fn marker(cell: &str, encrypted: Option<bool>) -> Value {
    json!({"properties": {(cell): {"properties": {
        "containsEncryptedSource": {"const": encrypted}
    }}}})
}

fn present(value: Value) -> Value {
    super::diagnostic_cell("present", value, json!({"type": ["boolean", "null"]}))
}
