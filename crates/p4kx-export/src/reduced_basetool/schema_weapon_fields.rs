// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::DecimalU64;
use schemars::{Schema, SchemaGenerator};
use serde_json::{Value, json};

use super::TABLE;
use crate::catalog_v3::catalog_item_alignment::PhysicalPort;

const MODEL: &str = "BasetoolModeInputs";
const SELECTION: &str = "BasetoolSelectionInputs";

pub(super) fn definitions(
    generator: &mut SchemaGenerator,
    state: &Schema,
    guid: &Schema,
) -> [(String, Value); 2] {
    let inputs = Inputs {
        state,
        ordinal: generator.subschema_for::<DecimalU64>(),
    };
    let port = generator.subschema_for::<PhysicalPort>();
    [
        (MODEL.to_owned(), inputs.model()),
        (SELECTION.to_owned(), inputs.selection(guid, &port)),
    ]
}

pub(super) fn modes() -> Value {
    table("model", MODEL)
}

pub(super) fn selections() -> Value {
    table("selection", SELECTION)
}

fn table(field: &str, definition: &str) -> Value {
    let payload = json!({"properties": {"value": {"$ref": format!("#/$defs/{definition}")}}});
    let row = json!({"properties": {(field): payload}});
    json!({"allOf": [
        {"$ref": TABLE},
        {"properties": {"rows": {"items": row}}}
    ]})
}

struct Inputs<'schema> {
    state: &'schema Schema,
    ordinal: Schema,
}

impl Inputs<'_> {
    fn cell(&self, value: &Value) -> Value {
        json!({
            "type": "object",
            "required": ["state", "value", "containsEncryptedSource"],
            "additionalProperties": false,
            "properties": {
                "state": self.state,
                "value": true,
                "containsEncryptedSource": {"type": ["boolean", "null"]}
            },
            "if": {"properties": {"state": {"const": "present"}}},
            "then": {"properties": {"value": value}},
            "else": {"properties": {"value": {"type": "null"}}}
        })
    }

    fn index(&self) -> Value {
        self.cell(&json!({"type": "integer", "minimum": 0, "maximum": u32::MAX}))
    }

    fn ordinal(&self) -> Value {
        nullable(&self.cell(&json!(self.ordinal)))
    }

    fn number(&self, kind: &str) -> Value {
        self.cell(&json!({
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
        }))
    }

    fn model(&self) -> Value {
        let mode = |tag, values| tagged(tag, &json!({"properties": {"values": values}}));
        json!({"allOf": [
            mode("charge", self.charge()),
            mode("conditional", self.conditional()),
            mode("burst", self.burst()),
        ]})
    }

    fn child(&self) -> Value {
        json!({
            "type": "object",
            "required": ["weaponAction", "actionSourceValueOrdinal"],
            "properties": {"weaponAction": self.index(), "actionSourceValueOrdinal": self.ordinal()}
        })
    }

    fn charge(&self) -> Value {
        let quantity = self.number("f32");
        let flag = self.cell(&json!({"type": "boolean"}));
        let modifier = self.cell(&json!({
            "type": "object", "required": ["damageMultiplier"],
            "properties": {"damageMultiplier": quantity}
        }));
        json!({
            "allOf": [self.child()],
            "required": ["chargeTime", "cooldownTime", "interpolateChargeBonus",
                         "fireOnlyOnFullCharge", "maxChargeModifier"],
            "properties": {
                "chargeTime": quantity, "cooldownTime": quantity,
                "interpolateChargeBonus": flag, "fireOnlyOnFullCharge": flag,
                "maxChargeModifier": modifier
            }
        })
    }

    fn conditional(&self) -> Value {
        let branches = self.cell(&json!({"type": "array", "items": self.cell(&self.child())}));
        json!({
            "type": "object",
            "required": ["conditionalWeaponActions", "defaultWeaponAction", "defaultActionSourceValueOrdinal"],
            "properties": {
                "conditionalWeaponActions": branches,
                "defaultWeaponAction": self.index(),
                "defaultActionSourceValueOrdinal": self.ordinal()
            }
        })
    }

    fn burst(&self) -> Value {
        let integer =
            self.cell(&json!({"type": "integer", "minimum": i32::MIN, "maximum": i32::MAX}));
        let scalar = self.number("f32");
        let channels = json!({"type": "object", "additionalProperties": self.number("f64")});
        let damage = self.cell(&json!({
            "type": "object", "required": ["perProjectile", "alpha", "nominalDps"],
            "properties": {"perProjectile": channels, "alpha": channels, "nominalDps": channels}
        }));
        json!({
            "type": "object",
            "required": ["shotCount", "cooldownTime", "fireRateRpm", "projectilesPerDischarge",
                         "launcherDamageMultiplier"],
            "properties": {
                "shotCount": self.cell(&json!({"type": "integer", "minimum": 0, "maximum": u8::MAX})),
                "cooldownTime": scalar, "fireRateRpm": integer,
                "projectileOutcome": {
                    "type": "object", "required": ["type"], "properties": {"type": {"type": "string"}}
                },
                "nominalFlightDistance": self.number("f64"), "damage": damage
            },
            "if": {"required": ["projectileOutcome"]},
            "then": {"properties": {
                "projectilesPerDischarge": nullable(&integer),
                "launcherDamageMultiplier": nullable(&scalar)
            }},
            "else": {
                "required": ["nominalFlightDistance", "damage"],
                "properties": {"projectilesPerDischarge": integer, "launcherDamageMultiplier": scalar}
            }
        })
    }

    fn selection(&self, guid: &Schema, port: &Schema) -> Value {
        let index = self.index();
        let secondary = self.cell(&json!({
            "type": "object", "required": ["conditionState"],
            "properties": {"conditionState": self.state, "magazineRecordIndex": index}
        }));
        let mount = json!({
            "type": "object",
            "required": ["port", "portName", "attachmentGuid", "magazineRecordIndex", "ammoRecordIndex"],
            "properties": {
                "port": port, "portName": self.cell(&json!({"type": "string"})),
                "attachmentGuid": self.cell(&json!(guid)),
                "magazineRecordIndex": index, "ammoRecordIndex": index
            }
        });
        tagged(
            "otherMagazineRoute",
            &json!({
                "properties": {
                    "reason": {"type": "string"},
                    "shouldIgnorePrimaryAmmoContainer": self.cell(&json!({"type": "boolean"})),
                    "directAmmoRecordIndex": index, "linkedAmmoRecordIndex": index,
                    "magazineRecordIndex": index, "ammoRecordIndex": index,
                    "secondaryMagazines": self.cell(&json!({"type": "array", "items": secondary})),
                    "defaultAttachments": {"type": "array", "items": mount},
                    "defaultAttachmentsComplete": {"type": "boolean"}
                },
                "dependentRequired": {
                    "defaultAttachments": ["defaultAttachmentsComplete"],
                    "defaultAttachmentsComplete": ["defaultAttachments"]
                }
            }),
        )
    }
}

fn tagged(tag: &str, detail: &Value) -> Value {
    json!({
        "if": {"type": "object", "required": ["type"], "properties": {"type": {"const": tag}}},
        "then": detail
    })
}

fn nullable(value: &Value) -> Value {
    json!({"anyOf": [value, {"type": "null"}]})
}
