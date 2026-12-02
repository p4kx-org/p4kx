// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::SourceValueState;
use schemars::Schema;
use schemars::generate::SchemaSettings;
use serde_json::{Map, Value, json};

use super::blueprints::PRESENTATIONS;
use super::contracts;
use super::entities::{ITEMS, SHIPS};
use super::jump_inventory::{CONNECTIONS, ENDPOINTS};
use super::mission_titles;
use super::plan;
use super::selected_tables::{Selection, is_staged_dataset};
use super::ship_equipment::LOADOUTS;
use crate::contract::{SCHEMA_VERSION, Source};
use crate::default_mount_editability::{MountCounts, VehicleMountCounts};
use crate::guid_text::CatalogGuid;
use crate::loadout::ledger::MissingVehicleSource;
use crate::ship_store_pledge::ShipStorePledges;

#[path = "schema_mission_titles.rs"]
mod template_diagnostics;
#[path = "schema_texts.rs"]
mod texts;

#[cfg(test)]
#[path = "schema_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "schema_mission_title_tests.rs"]
mod mission_title_tests;

const DRAFT: &str = "https://json-schema.org/draft/2020-12/schema";
const TABLE: &str = "#/$defs/BasetoolDatasetTable";
const MOUNT_EDITABILITY: &str = "BasetoolDefaultMountEditability";
const JUMP_DIAGNOSTIC: &str = "BasetoolJumpSourceDiagnostic";
const BLUEPRINT_PRODUCT_DIAGNOSTIC: &str = "BasetoolBlueprintProductDiagnostic";
const MISSION_TITLE_DIAGNOSTIC: &str = "BasetoolMissionTitleDiagnostic";

/// Returns the structural Draft 2020-12 schema of the reduced Basetool Catalog.
/// Dataset row interiors are governed by the selected-field contract.
#[must_use]
pub fn basetool_catalog_schema() -> Value {
    let mut generator = SchemaSettings::draft2020_12()
        .for_serialize()
        .into_generator();
    let source = generator.subschema_for::<Source<'static>>();
    let pledges = generator.subschema_for::<ShipStorePledges>();
    let state = generator.subschema_for::<SourceValueState>();
    let missing_source = generator.subschema_for::<MissingVehicleSource>();
    let guid = generator.subschema_for::<CatalogGuid>();
    let counts = generator.subschema_for::<MountCounts>();
    let vehicle = generator.subschema_for::<VehicleMountCounts>();
    let mut definitions = generator.definitions().clone();
    definitions.insert(
        MOUNT_EDITABILITY.to_owned(),
        mount_editability(&counts, &vehicle),
    );
    definitions.insert("BasetoolDatasetTable".to_owned(), dataset_table());
    definitions.insert(JUMP_DIAGNOSTIC.to_owned(), jump_source_diagnostic());
    definitions.insert(
        BLUEPRINT_PRODUCT_DIAGNOSTIC.to_owned(),
        guid_target_diagnostic("verifiedMissingProducedItemTarget", &guid),
    );

    definitions.insert(
        MISSION_TITLE_DIAGNOSTIC.to_owned(),
        guid_target_diagnostic("verifiedMissingTemplateTarget", &guid),
    );

    let catalog = catalog(
        &missing_source,
        [
            ("schemaVersion", json!({"const": SCHEMA_VERSION})),
            (
                "source",
                json!({"allOf": [source], "unevaluatedProperties": false}),
            ),
            (
                "shipStorePledges",
                json!({"allOf": [pledges], "unevaluatedProperties": false}),
            ),
            ("texts", texts::schema(&state)),
            ("exportHealth", health()),
            ("completeness", completeness()),
        ],
    );
    json!({
        "$schema": DRAFT,
        "$defs": definitions,
        "title": "P4KX reduced Basetool Catalog structure",
        "description": "Validates the versioned envelope, source metadata, required selected datasets, coverage shape, selected text containers, observed default mount counts and specified source diagnostics for Ships, Loadouts, Jump tables, Blueprint presentations, mission titles and their template-dependent contract fields. Other dataset row interiors follow the selected-field contract.",
        "type": "object",
        "additionalProperties": false,
        "required": ["format", "formatVersion", "catalog"],
        "properties": {
            "format": {"const": plan::FORMAT},
            "formatVersion": {"const": plan::FORMAT_VERSION},
            "catalog": catalog,
        }
    })
}

fn catalog(
    missing_source: &Schema,
    metadata: impl IntoIterator<Item = (&'static str, Value)>,
) -> Value {
    let mut properties = BTreeMap::from_iter(metadata);
    let mut sections = BTreeMap::<&str, BTreeMap<&str, Value>>::new();
    for path in plan::SELECTION
        .into_iter()
        .filter(|path| is_staged_dataset(path))
    {
        if let Some((section, dataset)) = path.split_once('.') {
            sections
                .entry(section)
                .or_default()
                .insert(dataset, table_for(path));
        } else if path == ITEMS {
            properties.insert(
                path,
                json!({
                    "type": "array", "items": {"type": "object", "properties": {
                        "defaultMountEditability": {"$ref": format!("#/$defs/{MOUNT_EDITABILITY}")}
                    }}
                }),
            );
        } else if path == SHIPS {
            properties.insert(path, ship_rows(missing_source));
        } else if path == LOADOUTS {
            properties.insert(path, loadout_rows(missing_source));
        } else {
            properties.insert(path, rows());
        }
    }
    for (section, datasets) in sections {
        properties.insert(section, closed_object(datasets));
    }
    closed_object(properties)
}

fn health() -> Value {
    closed_object([
        ("status", json!({"const": "complete"})),
        ("scope", json!({"const": plan::SELECTION.as_slice()})),
    ])
}

fn completeness() -> Value {
    let entries = plan::SELECTION
        .into_iter()
        .filter(|path| is_staged_dataset(path));
    let coverage: Vec<_> = entries
        .map(|path| {
            closed_object([
                ("path", json!({"const": path})),
                ("rows", json!({"type": "integer", "minimum": 0})),
                ("selection", json!({"const": Selection::for_path(path)})),
            ])
        })
        .collect();
    json!({
        "type": "array",
        "minItems": coverage.len(),
        "prefixItems": coverage,
        "items": false
    })
}

fn table_for(path: &str) -> Value {
    match path {
        ENDPOINTS => jump_unavailable_table(rows()),
        CONNECTIONS => jump_unavailable_table(json!({"type": "array", "maxItems": 0})),
        PRESENTATIONS => blueprint_presentation_table(),
        mission_titles::PATH => template_diagnostics::projected_titles(),
        contracts::PATH => template_diagnostics::contracts(),
        _ => json!({"$ref": TABLE}),
    }
}

fn jump_unavailable_table(unavailable_rows: Value) -> Value {
    let unavailable = closed_object([
        ("availability", json!({"const": "unavailable"})),
        ("rows", unavailable_rows),
        (
            "diagnostic",
            json!({"$ref": format!("#/$defs/{JUMP_DIAGNOSTIC}")}),
        ),
    ]);
    json!({"oneOf": [{"$ref": TABLE}, unavailable]})
}

fn jump_source_diagnostic() -> Value {
    closed_object([
        ("kind", json!({"const": "verifiedMissingContainerTargets"})),
        ("occurrences", json!({"type": "integer", "minimum": 1})),
    ])
}

fn blueprint_presentation_table() -> Value {
    let produced_item = diagnostic_cell(
        "unreadable",
        json!({"type": "null"}),
        json!({"type": "null"}),
    );
    let dismantle = diagnostic_cell("absent", json!({"type": "null"}), json!({"type": "null"}));
    json!({
        "allOf": [
            {"$ref": TABLE},
            {
                "properties": {"rows": {
                    "items": {
                        "if": {"required": ["diagnostic"]},
                        "then": {
                            "required": ["producedItem", "dismantle"],
                            "properties": {
                                "diagnostic": {"$ref": format!("#/$defs/{BLUEPRINT_PRODUCT_DIAGNOSTIC}")},
                                "producedItem": produced_item,
                                "dismantle": dismantle
                            }
                        },
                        "else": {"not": {
                            "required": ["producedItem"],
                            "properties": {"producedItem": {
                                "type": "object",
                                "required": ["state"],
                                "properties": {"state": {"const": "unreadable"}}
                            }}
                        }}
                    }
                }}
            }
        ]
    })
}

fn guid_target_diagnostic(kind: &str, guid: &Schema) -> Value {
    closed_object([
        ("kind", json!({"const": kind})),
        (
            "targetGuid",
            diagnostic_cell("present", json!(guid), json!({"type": ["boolean", "null"]})),
        ),
    ])
}

fn diagnostic_cell(state: &str, value: Value, encryption: Value) -> Value {
    closed_object([
        ("state", json!({"const": state})),
        ("value", value),
        ("containsEncryptedSource", encryption),
    ])
}

fn dataset_table() -> Value {
    json!({
        "allOf": [
            closed_object([
                ("availability", json!({"enum": ["available", "absent"]})),
                ("rows", rows()),
            ]),
            {
                "if": {"properties": {"availability": {"const": "absent"}}, "required": ["availability"]},
                "then": {"properties": {"rows": {"maxItems": 0}}}
            }
        ]
    })
}

fn mount_editability(counts: &Schema, vehicle: &Schema) -> Value {
    let value = json!({
        "allOf": [counts],
        "required": ["vehicleRecordCount", "byVehicle"],
        "properties": {
            "vehicleRecordCount": {"type": "integer", "minimum": 0},
            "byVehicle": {"type": "array", "items": {
                "allOf": [vehicle], "unevaluatedProperties": false
            }}
        },
        "unevaluatedProperties": false
    });
    diagnostic_cell("present", value, json!({"type": ["boolean", "null"]}))
}

fn ship_rows(missing_source: &Schema) -> Value {
    let cell = json!({
        "if": {"type": "object", "required": ["missingSource"]},
        "then": {
            "required": ["state", "value", "containsEncryptedSource"],
            "properties": {"missingSource": missing_source}
        }
    });
    json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": {
                "vehicleKind": cell,
                "mass": cell,
                "massBasis": cell,
                "hullHealth": cell
            }
        }
    })
}

fn loadout_rows(missing_source: &Schema) -> Value {
    json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": {"portInventoryMissingSource": missing_source}
        }
    })
}

fn rows() -> Value {
    json!({"type": "array", "items": {"type": "object"}})
}

fn closed_object(properties: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    let properties: Map<_, _> = properties
        .into_iter()
        .map(|(name, property)| (name.to_owned(), property))
        .collect();
    let required: Vec<_> = properties.keys().collect();
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false
    })
}
