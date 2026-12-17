// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::{Value, json};

use crate::catalog_v3::cargo_source::{self, CargoUnit};

const FLOAT: &str = "BasetoolCargoMeasurement";
const VOLUME: &str = "BasetoolCargoVolume";
const DIMENSIONS: &str = "BasetoolCargoDimensions";

pub(super) fn definitions() -> [(String, Value); 3] {
    let dimensions = super::closed_object(
        ["x", "y", "z"].map(|axis| (axis, json!({"$ref": format!("#/$defs/{FLOAT}")}))),
    );
    [
        (FLOAT.to_owned(), cell(super::float("f32"))),
        (VOLUME.to_owned(), cell(volume())),
        (DIMENSIONS.to_owned(), cell(dimensions)),
    ]
}

pub(super) fn items() -> Value {
    let attachment = json!({
        "dependentRequired": {
            "inventoryOccupancyVolume": ["inventoryOccupancyDimensions"],
            "inventoryOccupancyDimensions": ["inventoryOccupancyVolume"]
        },
        "properties": {
            "inventoryOccupancyVolume": {"$ref": format!("#/$defs/{VOLUME}")},
            "inventoryOccupancyDimensions": {"$ref": format!("#/$defs/{DIMENSIONS}")}
        }
    });
    let component = json!({
        "if": {"required": ["kind"], "properties": {"kind": {"const": "attachment"}}},
        "then": {"properties": {"value": {"properties": {"value": attachment}}}}
    });
    let row =
        json!({"properties": {"components": {"properties": {"value": {"items": component}}}}});
    json!({"allOf": [
        {"$ref": super::TABLE},
        {"properties": {"rows": {"items": row}}}
    ]})
}

fn present(value: Value) -> Value {
    super::diagnostic_cell("present", value, json!({"type": ["boolean", "null"]}))
}

fn cell(value: Value) -> Value {
    let empty = |state| {
        super::diagnostic_cell(
            state,
            json!({"type": "null"}),
            json!({"type": ["boolean", "null"]}),
        )
    };
    json!({"oneOf": [present(value), empty("absent"), empty("null")]})
}

fn volume() -> Value {
    let standard = json!({"$ref": format!("#/$defs/{FLOAT}")});
    let integer = cell(json!({"type": "integer", "minimum": i32::MIN, "maximum": i32::MAX}));
    let base = super::closed_object([
        ("kind", json!({"const": "base"})),
        ("sourceType", present(json!({"const": cargo_source::BASE}))),
    ]);
    let unknown = super::closed_object([
        ("kind", json!({"const": "unknownUnit"})),
        ("sourceType", present(json!({"type": "string"}))),
    ]);
    json!({"oneOf": [
        base, unknown,
        amount("standardCargoUnit", CargoUnit::Standard, standard),
        amount("centiCargoUnit", CargoUnit::Centi, integer.clone()),
        amount("microCargoUnit", CargoUnit::Micro, integer)
    ]})
}

fn amount(kind: &str, unit: CargoUnit, value: Value) -> Value {
    super::closed_object([
        ("kind", json!({"const": kind})),
        ("sourceType", present(json!({"const": unit.source_type()}))),
        (unit.amount_field(), value),
    ])
}
