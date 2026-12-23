// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::DecimalU64;
use schemars::{Schema, SchemaGenerator};
use serde_json::{Value, json};

use super::{TABLE, closed_object, diagnostic_cell};
use crate::catalog_queries::equipment::{DistanceUnit, DpsUnit};
use crate::catalog_v3::catalog_ammo_bindings::weapon_attachments;
use crate::catalog_v3::catalog_ammo_bindings::weapon_attachments::DeclaredContainer;
use crate::catalog_v3::catalog_ammo_bindings::weapon_attachments::UnplacedReason;
use crate::catalog_v3::catalog_item_alignment::PhysicalPort;

const BEAM: &str = "BasetoolBeamInputs";
const LASER: &str = "BasetoolMiningLaser";
const MODIFIER: &str = "BasetoolMiningModifier";
const MODEL: &str = "BasetoolModeInputs";
const SEQUENCE: &str = "BasetoolSequenceInputs";
const SELECTION: &str = "BasetoolSelectionInputs";

pub(super) fn definitions(
    generator: &mut SchemaGenerator,
    state: &Schema,
    guid: &Schema,
) -> [(String, Value); 6] {
    let inputs = Inputs {
        state,
        ordinal: generator.subschema_for::<DecimalU64>(),
    };
    let port = generator.subschema_for::<PhysicalPort>();
    [
        (BEAM.to_owned(), inputs.beam()),
        (LASER.to_owned(), inputs.laser(guid)),
        (MODIFIER.to_owned(), inputs.modifier()),
        (MODEL.to_owned(), inputs.model()),
        (SEQUENCE.to_owned(), inputs.sequence()),
        (
            SELECTION.to_owned(),
            inputs.selection(guid, &port, generator),
        ),
    ]
}

pub(super) fn lasers() -> Value {
    table(&json!({"$ref": format!("#/$defs/{LASER}")}))
}

pub(super) fn actions() -> Value {
    let action = |tag, definition: &str| {
        tagged(
            tag,
            &json!({
                "required": ["value"],
                "properties": {"value": {"$ref": format!("#/$defs/{definition}")}}
            }),
        )
    };
    let kind = json!({"allOf": [action("beam", BEAM), action("sequence", SEQUENCE)]});
    let node = json!({"properties": {"kind": kind}});
    table(&json!({"properties": {"actionNodes": {"type": "array", "items": node}}}))
}

pub(super) fn modes() -> Value {
    projection("model", MODEL)
}

pub(super) fn selections() -> Value {
    projection("selection", SELECTION)
}

fn projection(field: &str, definition: &str) -> Value {
    let payload = json!({"properties": {"value": {"$ref": format!("#/$defs/{definition}")}}});
    table(&json!({"properties": {(field): payload}}))
}

fn table(row: &Value) -> Value {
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
        super::sourced_cell(self.state, value)
    }

    fn index(&self) -> Value {
        self.cell(&json!({"type": "integer", "minimum": 0, "maximum": u32::MAX}))
    }

    fn ordinal(&self) -> Value {
        nullable(&self.cell(&json!(self.ordinal)))
    }

    fn number(&self, kind: &str) -> Value {
        self.cell(&super::float(kind))
    }

    fn modifier(&self) -> Value {
        self.cell(&closed_object([
            ("sourceType", self.cell(&json!({"type": "string"}))),
            ("value", self.number("f32")),
        ]))
    }

    fn laser(&self, guid: &Schema) -> Value {
        let owner = |value| diagnostic_cell("present", value, json!({"type": ["boolean", "null"]}));
        let index = || owner(json!({"type": "integer", "minimum": 0, "maximum": u32::MAX}));
        let flag = || self.cell(&json!({"type": "boolean"}));
        let modifier = || json!({"$ref": format!("#/$defs/{MODIFIER}")});
        let modifiers = closed_object([
            ("isOptimalRateGood", flag()),
            ("laserInstability", modifier()),
            ("optimalChargeWindowSizeModifier", modifier()),
            ("resistanceModifier", modifier()),
            ("shatterdamageModifier", modifier()),
            ("clusterFactorModifier", modifier()),
            ("optimalChargeWindowRateModifier", modifier()),
            ("catastrophicChargeWindowRateModifier", modifier()),
        ]);
        let filter = closed_object([("filterModifier", modifier())]);
        closed_object([
            ("ownerGuid", owner(json!(guid))),
            ("ownerRecordIndex", index()),
            ("componentOrdinal", index()),
            ("throttleLerpSpeed", self.number("f32")),
            ("throttleMinimum", self.number("f32")),
            ("usesPowerThrottle", flag()),
            ("miningLaserModifiers", self.cell(&modifiers)),
            ("filterParams", self.cell(&filter)),
        ])
    }

    fn beam(&self) -> Value {
        let text = self.cell(&json!({"type": "string"}));
        let damage = self.cell(&json!({
            "type": "object",
            "required": ["sourceType", "type"],
            "properties": {"sourceType": text, "type": {"type": "string"}}
        }));
        let range = self.number("f32");
        let unit = json!({"const": DistanceUnit::Metres});
        json!({
            "type": "object",
            "required": ["hitType", "damagePerSecond", "damagePerSecondUnit"],
            "properties": {
                "hitType": text,
                "damagePerSecond": damage,
                "damagePerSecondUnit": {"const": DpsUnit::DamagePointsPerSecond},
                "fullDamageRange": range, "fullDamageRangeUnit": unit,
                "zeroDamageRange": range, "zeroDamageRangeUnit": unit
            },
            "dependentRequired": {
                "fullDamageRange": ["fullDamageRangeUnit", "zeroDamageRange", "zeroDamageRangeUnit"],
                "fullDamageRangeUnit": ["fullDamageRange"],
                "zeroDamageRange": ["fullDamageRange"],
                "zeroDamageRangeUnit": ["zeroDamageRange"]
            }
        })
    }

    fn model(&self) -> Value {
        let mode = |tag, values| tagged(tag, &json!({"properties": {"values": values}}));
        json!({"allOf": [
            mode("charge", self.charge()),
            mode("conditional", self.conditional()),
            mode("burst", self.burst()),
        ]})
    }

    #[must_use]
    fn child(&self) -> Value {
        json!({"allOf": [self.child_link()], "required": ["actionSourceValueOrdinal"]})
    }

    #[must_use]
    fn child_link(&self) -> Value {
        json!({
            "type": "object",
            "required": ["weaponAction"],
            "properties": {"weaponAction": self.index(), "actionSourceValueOrdinal": self.ordinal()}
        })
    }

    #[must_use]
    fn sequence(&self) -> Value {
        let text = self.cell(&json!({"type": "string"}));
        let entry = json!({
            "allOf": [self.child_link()],
            "properties": {
                "delay": self.number("f32"),
                "unit": text,
                "repetitions": self.cell(&json!({
                    "type": "integer", "minimum": i32::MIN, "maximum": i32::MAX
                }))
            },
            "dependentRequired": {
                "delay": ["unit", "repetitions", "actionSourceValueOrdinal"],
                "unit": ["delay", "repetitions"],
                "repetitions": ["delay", "unit"]
            }
        });
        let entries = self.cell(&json!({"type": "array", "items": self.cell(&entry)}));
        json!({
            "type": "object", "required": ["mode", "sequenceEntries"],
            "properties": {"mode": text, "sequenceEntries": entries}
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

    fn selection(&self, guid: &Schema, port: &Schema, generator: &mut SchemaGenerator) -> Value {
        let index = self.index();
        let secondary = self.cell(&json!({
            "type": "object", "required": ["conditionState"],
            "properties": {"conditionState": self.state, "magazineRecordIndex": index}
        }));
        let mount = json!({
            "type": "object",
            "required": ["port", "portName", "attachmentGuid", "magazineRecordIndex", "ammoRecordIndex", "declaredContainer"],
            "properties": {
                "port": port, "portName": self.cell(&json!({"type": "string"})),
                "attachmentGuid": self.cell(&json!(guid)),
                "magazineRecordIndex": index, "ammoRecordIndex": index,
                "declaredContainer": generator.subschema_for::<DeclaredContainer>()
            }
        });
        let unplaced = json!({
            "type": "object",
            "required": ["portName", "entityClassName", "entityClassReference", "reasons"],
            "properties": {
                "portName": nullable(&self.cell(&json!({"type": "string"}))),
                "entityClassName": nullable(&self.cell(&json!({"type": "string"}))),
                "entityClassReference": nullable(&self.cell(&json!(guid))),
                "reasons": {"type": "array", "minItems": 1, "uniqueItems": true,
                    "items": generator.subschema_for::<UnplacedReason>()}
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
                    "defaultAttachmentsComplete": {"type": "boolean"},
                    "unplacedAttachments": {"type": "array", "items": unplaced}
                },
                "allOf": [weapon_attachments::coverage_rule()],
                "dependentRequired": {
                    "defaultAttachments": ["defaultAttachmentsComplete", "unplacedAttachments"],
                    "defaultAttachmentsComplete": ["defaultAttachments", "unplacedAttachments"],
                    "unplacedAttachments": ["defaultAttachments", "defaultAttachmentsComplete"]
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
