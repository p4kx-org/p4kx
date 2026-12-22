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
use super::selected_tables::is_staged_dataset;
use super::ship_equipment::LOADOUTS;
use crate::contract::{SCHEMA_VERSION, Source};
use crate::contract_loadout::port_mount_flags::PortMountFlags;
use crate::default_mount_editability::{MountCounts, VehicleMountCounts};
use crate::guid_text::CatalogGuid;
use crate::loadout::ledger::MissingVehicleSource;
use crate::ship_store_pledge::ShipStorePledges;

#[path = "schema_cargo_occupancy.rs"]
mod cargo_occupancy;
#[path = "schema_jumps.rs"]
mod jumps;
#[path = "schema_loadout_inputs.rs"]
mod loadout_inputs;
#[path = "schema_loadouts.rs"]
mod loadouts;
#[path = "schema_scope.rs"]
mod scope;
#[path = "schema_shops.rs"]
mod shop_diagnostics;
#[path = "schema_mission_titles.rs"]
mod template_diagnostics;
#[path = "schema_texts.rs"]
mod texts;
#[path = "schema_weapon_fields.rs"]
mod weapon_fields;

#[cfg(test)]
#[path = "schema_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "schema_mission_title_tests.rs"]
mod mission_title_tests;

#[cfg(test)]
#[path = "schema_weapon_field_tests.rs"]
mod weapon_field_tests;

const DRAFT: &str = "https://json-schema.org/draft/2020-12/schema";
const TABLE: &str = "#/$defs/BasetoolDatasetTable";
const MOUNT_EDITABILITY: &str = "BasetoolDefaultMountEditability";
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
    let port_flags = generator.subschema_for::<PortMountFlags<'static>>();
    let counts = generator.subschema_for::<MountCounts>();
    let vehicle = generator.subschema_for::<VehicleMountCounts>();
    let weapon_definitions = weapon_fields::definitions(&mut generator, &state, &guid);
    let mut definitions = generator.definitions().clone();
    definitions.extend(weapon_definitions);
    definitions.insert(
        "BasetoolLoadoutInputs".to_owned(),
        loadout_inputs::schema(&state, &guid),
    );
    definitions.extend(cargo_occupancy::definitions());
    definitions.insert(
        MOUNT_EDITABILITY.to_owned(),
        mount_editability(&counts, &vehicle),
    );
    definitions.insert("BasetoolDatasetTable".to_owned(), dataset_table());
    definitions.insert(
        "BasetoolLoadoutPort".to_owned(),
        loadouts::port(&state, &port_flags),
    );
    definitions.insert(jumps::DIAGNOSTIC.to_owned(), jumps::diagnostic());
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
            ("exportHealth", scope::health()),
            ("completeness", scope::completeness()),
        ],
    );
    envelope(&definitions, &catalog)
}

fn envelope(definitions: &Map<String, Value>, catalog: &Value) -> Value {
    json!({
        "$schema": DRAFT,
        "$defs": definitions,
        "title": "P4KX reduced Basetool Catalog structure",
        "description": "Validates the versioned envelope, source metadata, required selected datasets, coverage shape, selected text containers, observed default mount counts, loadout fields, optional mode and declaration inputs, resolved Loadout Record indices and specified source diagnostics for Ships, Loadouts, Jump tables, Shop resolutions, Blueprint presentations, mission titles and their template-dependent contract fields. Other dataset row interiors follow the selected-field contract.",
        "type": "object",
        "additionalProperties": false,
        "required": ["format", "formatVersion", "catalog"],
        "allOf": [{"properties": {"catalog": scope::profiles()}},
            {"properties": {"catalog": {"$ref": "#/$defs/BasetoolLoadoutInputs"}}}],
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
            properties.insert(path, loadouts::rows(missing_source));
        } else {
            properties.insert(path, rows());
        }
    }
    for (section, datasets) in sections {
        let schema = closed_object_except(datasets, |name| scope::optional(section, name));
        properties.insert(section, schema);
    }
    let mut catalog = closed_object(properties);
    jumps::require_paired_diagnostics(&mut catalog);
    catalog
}

fn table_for(path: &str) -> Value {
    match path {
        ENDPOINTS => jumps::endpoints(),
        CONNECTIONS => jumps::connections(),
        PRESENTATIONS => blueprint_presentation_table(),
        super::item_definitions::PATH => cargo_occupancy::items(),
        super::shops::RESOLUTIONS => shop_diagnostics::resolutions(),
        mission_titles::PATH => template_diagnostics::projected_titles(),
        contracts::PATH => template_diagnostics::contracts(),
        super::mining_lasers::PATH => weapon_fields::lasers(),
        super::weapon_actions::PATH => weapon_fields::actions(),
        super::weapon_combat_bases::PATH => weapon_fields::modes(),
        super::weapon_projectile_ammo_selections::PATH => weapon_fields::selections(),
        _ => json!({"$ref": TABLE}),
    }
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

fn float(kind: &str) -> Value {
    json!({
        "type": "object",
        "required": ["type", "finite"],
        "properties": {
            "type": {"const": kind},
            "finite": {"type": ["number", "null"]},
            "nonFinite": {"type": "string"}
        },
        "if": {"properties": {"finite": {"type": "null"}}},
        "then": {"required": ["nonFinite"]},
        "else": {"not": {"required": ["nonFinite"]}}
    })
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
    let tags = json!({
        "type": "object", "additionalProperties": false,
        "required": ["state", "value", "containsEncryptedSource"],
        "properties": {
            "state": {"enum": ["present", "absent", "unreadable"]},
            "value": {"type": ["array", "null"], "items": {"type": "string", "minLength": 1}},
            "containsEncryptedSource": {"type": ["boolean", "null"]},
            "missingSource": missing_source
        },
        "dependentSchemas": {
            "missingSource": {
                "properties": {"containsEncryptedSource": {"enum": [true, null]}},
                "if": {"properties": {"missingSource": {"properties": {
                    "kind": {"const": "vehicleImplementation"}
                }}}},
                "then": {"properties": {"state": {"const": "unreadable"}}}
            }
        },
        "if": {"properties": {"state": {"const": "present"}}},
        "then": {"properties": {"value": {"type": "array"}}},
        "else": {"properties": {"value": {"type": "null"}}}
    });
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
            "dependentRequired": {
                "itemPortTags": ["requiredItemTags"],
                "requiredItemTags": ["itemPortTags"]
            },
            "properties": {
                "itemPortTags": tags,
                "requiredItemTags": tags,
                "vehicleKind": cell,
                "mass": cell,
                "massBasis": cell,
                "hullHealth": cell
            }
        }
    })
}

fn sourced_cell(state: &Schema, value: &Value) -> Value {
    json!({
        "type": "object",
        "required": ["state", "value", "containsEncryptedSource"],
        "additionalProperties": false,
        "properties": {
            "state": state,
            "value": true,
            "containsEncryptedSource": {"type": ["boolean", "null"]}
        },
        "if": {"properties": {"state": {"const": "present"}}},
        "then": {"properties": {"value": value}},
        "else": {"properties": {"value": {"type": "null"}}}
    })
}

fn rows() -> Value {
    json!({"type": "array", "items": {"type": "object"}})
}

fn closed_object(properties: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    closed_object_except(properties, |_| false)
}

fn closed_object_except(
    properties: impl IntoIterator<Item = (&'static str, Value)>,
    optional: impl Fn(&str) -> bool,
) -> Value {
    let properties: Map<_, _> = properties
        .into_iter()
        .map(|(name, property)| (name.to_owned(), property))
        .collect();
    let required: Vec<_> = properties.keys().filter(|name| !optional(name)).collect();
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false
    })
}
