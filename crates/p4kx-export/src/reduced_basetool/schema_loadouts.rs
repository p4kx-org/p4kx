// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use schemars::Schema;
use serde_json::{Value, json};

use super::{diagnostic_cell, sourced_cell};

fn ports() -> Value {
    json!({"type": "array", "items": {"$ref": "#/$defs/BasetoolLoadoutPort"}})
}

pub(super) fn port(state: &Schema, port_flags: &Schema) -> Value {
    let index = diagnostic_cell(
        "present",
        json!({"type": "integer", "minimum": 0, "maximum": u32::MAX}),
        json!({"type": ["boolean", "null"]}),
    );
    json!({
        "type": "object",
        "properties": {
            "itemRecordIndex": index,
            "mountFlags": sourced_cell(state, &json!(port_flags)),
            "visibility": sourced_cell(state, &json!({"type": "string"})),
            "ports": ports()
        }
    })
}

pub(super) fn rows(missing_source: &Schema) -> Value {
    json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": {"portInventoryMissingSource": missing_source, "ports": ports()}
        }
    })
}
