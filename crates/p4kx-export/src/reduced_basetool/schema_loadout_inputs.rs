// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use schemars::Schema;
use serde_json::{Value, json};

use super::{closed_object, float, sourced_cell};

struct Inputs<'schema> {
    state: &'schema Schema,
    guid: &'schema Schema,
}

pub(super) fn schema(state: &Schema, guid: &Schema) -> Value {
    let inputs = Inputs { state, guid };
    let thrusters = inputs.component([
        ("thrustCapacity", inputs.number()),
        ("thrustCapacityNew", inputs.number()),
        ("thrusterType", inputs.text()),
    ]);
    let turrets = inputs.component([("allowVehiclePilot", inputs.flag())]);
    json!({"properties": {
        "configurations": {"properties": {
            "ifcs": rows(&inputs.controller()),
            "thrusters": rows(&thrusters),
            "turretHealth": rows(&turrets),
            "weaponActions": rows(&inputs.weapon()),
            "resourceComponents": rows(&inputs.resource())
        }},
        "definitions": {"properties": {
            "resourceNetworkGlobals": rows(&inputs.globals()),
            "ammoDefinitions": rows(&inputs.ammunition())
        }},
        "declarations": {"properties": {"resourceNetworkLinks": rows(&inputs.pools())}},
        "ships": {"items": {"properties": {"radarProperties": inputs.radar()}}}
    }})
}

fn rows(shape: &Value) -> Value {
    json!({"properties": {"rows": {"items": shape}}})
}

impl Inputs<'_> {
    fn cell(&self, value: &Value) -> Value {
        sourced_cell(self.state, value)
    }

    fn number(&self) -> Value {
        self.cell(&float("f32"))
    }

    fn text(&self) -> Value {
        self.cell(&json!({"type": "string"}))
    }

    fn flag(&self) -> Value {
        self.cell(&json!({"type": "boolean"}))
    }

    fn index(&self) -> Value {
        self.cell(&json!({"type": "integer", "minimum": 0, "maximum": u32::MAX}))
    }

    fn integer(&self) -> Value {
        self.cell(&json!({"type": "integer", "minimum": i32::MIN, "maximum": i32::MAX}))
    }

    fn list(&self, slot: &Value) -> Value {
        self.cell(&json!({"type":"array", "items": self.cell(slot)}))
    }

    fn numbers(&self, names: &[&'static str]) -> Value {
        self.cell(&closed_object(
            names.iter().map(|name| (*name, self.number())),
        ))
    }

    fn component<const N: usize>(&self, fields: [(&'static str, Value); N]) -> Value {
        closed_object(
            [
                ("ownerGuid", self.cell(&json!(self.guid))),
                ("ownerRecordIndex", self.index()),
                ("componentOrdinal", self.index()),
            ]
            .into_iter()
            .chain(fields),
        )
    }

    fn controller(&self) -> Value {
        let vector = || self.numbers(&["x", "y", "z"]);
        let burn = || {
            self.cell(&closed_object([
                ("afterburnAngVelocityMultiplier", vector()),
                ("capacitorMax", self.number()),
                ("capacitorRegenPerSec", self.number()),
                ("capacitorRegenDelayAfterUse", self.number()),
                ("capacitorAfterburnerIdleCost", self.number()),
                ("capacitorAfterburnerLinearCost", self.number()),
                ("capacitorAfterburnerAngularCost", self.number()),
            ]))
        };
        self.component([
            ("scmSpeed", self.number()),
            ("maxSpeed", self.number()),
            ("boostSpeedForward", self.number()),
            ("boostSpeedBackward", self.number()),
            ("maxAngularVelocity", vector()),
            ("afterburner", burn()),
            ("afterburnerNew", burn()),
        ])
    }

    fn radar(&self) -> Value {
        let manual = closed_object([
            ("type", json!({"const": "manual"})),
            ("crossSection", self.numbers(&["x", "y", "z"])),
        ]);
        let other = closed_object([("type", json!({"enum": ["base", "actor", "sdf"]}))]);
        let section = self.cell(&json!({"oneOf": [manual, other]}));
        self.cell(&closed_object([("crossSectionParams", section)]))
    }

    fn pools(&self) -> Value {
        let pool = closed_object([
            ("sourceType", self.text()),
            ("itemType", self.text()),
            ("poolSize", self.integer()),
            ("maxItemCount", self.integer()),
        ]);
        let setup = closed_object([
            ("maxDefaultDistribution", self.flag()),
            ("itemPools", self.list(&pool)),
        ]);
        self.component([("resourceNetworkPowerPools", self.cell(&setup))])
    }

    fn globals(&self) -> Value {
        let distribution = closed_object([
            ("powerDistPoolsFillMin", self.flag()),
            ("powerDistCoolerMin", self.number()),
            ("powerDistPoolsProportion", self.number()),
            ("poolDefaultWeapons", self.number()),
            ("poolDefaultEngines", self.number()),
            ("poolDefaultShields", self.number()),
        ]);
        let entry = closed_object([
            ("sourceType", self.text()),
            ("additiveModifier", self.integer()),
        ]);
        let power = closed_object([("modifiers", self.list(&entry))]);
        closed_object([
            ("guid", self.cell(&json!(self.guid))),
            ("recordIndex", self.index()),
            ("className", self.text()),
            ("recordPath", self.text()),
            ("defaultPowerDistributionParams", self.cell(&distribution)),
            ("powerParams", self.cell(&power)),
            ("maxPowerToCoolantRatio", self.number()),
            ("powerBaseConversionRate", self.number()),
        ])
    }

    fn resource(&self) -> Value {
        let signature = || self.numbers(&["nominalSignature", "decayRate"]);
        let params = self.cell(&closed_object([
            ("EMSignature", signature()),
            ("IRSignature", signature()),
        ]));
        let state = json!({"properties": {"signatureParams": params}});
        json!({"properties": {"states": self.list(&state)}})
    }

    fn weapon(&self) -> Value {
        let regen = self.numbers(&[
            "initialRegenPerSec",
            "maxRegenPerSec",
            "requestedRegenPerSec",
            "maxAmmoLoad",
            "requestedAmmoLoad",
            "regenerationCooldown",
            "regenerationCostPerBullet",
        ]);
        let payload = json!({"properties": {
            "heatPerShot": self.number(), "spinUpTime": self.number(),
            "spinDownTime": self.number(), "fireDuringSpinUp": self.flag(),
        }});
        let node = json!({"properties":{"kind":{"properties":{"value":payload}}}});
        json!({"properties": {
            "weaponRegenConsumerParams": regen,
            "actionNodes": {"items":node}
        }})
    }

    fn ammunition(&self) -> Value {
        let damage = || {
            self.cell(&json!({"type":"object", "required":["type"],
            "properties":{"type":{"enum":["base","info","parameters"]}}}))
        };
        let drop = closed_object([
            ("damageDropMinDistance", damage()),
            ("damageDropPerMeter", damage()),
            ("damageDropMinDamage", damage()),
        ]);
        let payload = json!({"properties": {
            "penetrationParams": self.numbers(&["basePenetrationDistance","nearRadius","farRadius"]),
            "pierceabilityParams": self.numbers(&["maxPenetrationThickness"]),
            "damageDropParams": self.cell(&drop),
        }});
        let projectile = json!({"properties":{"kind":{"properties":{"value":payload}}}});
        json!({"properties":{"projectileParams": self.cell(&projectile)}})
    }
}
