// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::{Value, json};

use super::{MISSION_TITLE_DIAGNOSTIC, TABLE, diagnostic_cell};
use crate::mission_entry_source::origins::IDENTITY_AND_STANDING;
use crate::mission_standing::requirement_names;

pub(super) fn projected_titles() -> Value {
    table(&title_rule(true))
}

pub(super) fn contracts() -> Value {
    let annotated_choice = json!({"type": "object", "required": ["diagnostic"]});
    let selected_title = diagnostic_cell(
        "present",
        json!({"type": "string", "minLength": 1}),
        json!({"type": ["boolean", "null"]}),
    );
    table(&json!({
        "allOf": [
            title_rule(false),
            contract_origins(),
            {
                "if": {"anyOf": [
                    required_property("canBeShared", &annotated_choice),
                    required_property("illegal", &annotated_choice)
                ]},
                "then": {"anyOf": [
                    {"required": ["titleDiagnostic"]},
                    {
                        "required": ["title", "templateGuid"],
                        "properties": {"title": selected_title, "templateGuid": {"type": "null"}}
                    }
                ]},
                "properties": {
                    "canBeShared": template_choice(),
                    "illegal": template_choice()
                }
            }
        ]
    }))
}

fn contract_origins() -> Value {
    let names = requirement_names().collect::<Vec<_>>().join("|");
    let standing = format!("^/standingRequirements/(0|[1-9][0-9]*)/({names})$");
    json!({
        "required": ["fieldOrigins"],
        "properties": {
            "fieldOrigins": {
                "type": "object",
                "required": IDENTITY_AND_STANDING,
                "propertyNames": {"anyOf": [
                    {"enum": IDENTITY_AND_STANDING},
                    {"pattern": standing}
                ]},
                "additionalProperties": {
                    "type": "object",
                    "required": ["containsEncryptedSource"],
                    "properties": {"containsEncryptedSource": {"type": ["boolean", "null"]}},
                    "additionalProperties": false
                }
            }
        }
    })
}

fn table(row: &Value) -> Value {
    json!({
        "allOf": [
            {"$ref": TABLE},
            {"properties": {"rows": {"items": row}}}
        ]
    })
}

fn title_rule(projected: bool) -> Value {
    let (diagnosed, unexplained) = if projected {
        (
            json!({
                "type": "object",
                "required": ["key", "translations"],
                "properties": {
                    "key": unreadable_cell(),
                    "translations": {"type": "object", "maxProperties": 0}
                }
            }),
            required_property("key", &unreadable_state()),
        )
    } else {
        (unreadable_cell(), unreadable_state())
    };
    json!({
        "if": {"required": ["titleDiagnostic"]},
        "then": {
            "required": ["title"],
            "properties": {"title": diagnosed, "titleDiagnostic": template_diagnostic()}
        },
        "else": {"not": required_property("title", &unexplained)}
    })
}

fn template_choice() -> Value {
    json!({
        "type": "object",
        "if": {"required": ["diagnostic"]},
        "then": {
            "required": ["value", "layer"],
            "properties": {
                "value": unreadable_cell(),
                "layer": unreadable_cell(),
                "diagnostic": template_diagnostic()
            }
        },
        "else": {"not": {"anyOf": [
            required_property("value", &unreadable_state()),
            required_property("layer", &unreadable_state())
        ]}}
    })
}

fn template_diagnostic() -> Value {
    json!({"$ref": format!("#/$defs/{MISSION_TITLE_DIAGNOSTIC}")})
}

fn unreadable_cell() -> Value {
    diagnostic_cell(
        "unreadable",
        json!({"type": "null"}),
        json!({"enum": [true, null]}),
    )
}

fn unreadable_state() -> Value {
    required_property("state", &json!({"const": "unreadable"}))
}

fn required_property(field: &str, constraint: &Value) -> Value {
    json!({"type": "object", "required": [field], "properties": {(field): constraint}})
}
