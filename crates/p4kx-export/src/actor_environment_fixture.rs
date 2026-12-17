// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};

use super::super::{FORCE_REACTIONS, MOVEMENT_MODIFIERS, STATUS_EFFECTS};

const SUSTAINED: &str = "SActorForceReactionSustainedForceDef";
const IMPULSE: &str = "SActorForceReactionSustainedImpulseDef";
const EXTERNAL: &str = "ActorExternalForceMovementModifiers";
const MOVEMENT: &str = "ActorForceMovementModifierConfig";
const STAT: &str = "ActorStatData";
const SETUP_BASE: &str = "StatusEffectSetupBase";
const SETUP: &str = "StatusEffectSetup";
const PRESET: &str = "StatusEffectSetupPreset";
const STATUS: &str = "ActorStatusData";
const TRIGGER: &str = "StatusEffectTrigger";
const MULTIPLE: &str = "StatusEffectMultipleTrigger";
const EFFECT: &str = "StatusEffectValue";
const DAMAGE: &str = "StatusEffectDamage";
const CURVE: &str = "StatusEffectDamageNonLinear";

pub(super) fn data() -> Vec<u8> {
    let builder = DataForgeBuilder::new().version(8);
    let builder = wind(builder);
    let builder = status(builder);
    effect_triggers(builder)
        .record(force_reactions())
        .record(movement())
        .record(effects())
        .build()
}

fn wind(builder: DataForgeBuilder) -> DataForgeBuilder {
    builder
        .structure(TestStruct::new(FORCE_REACTIONS).field(
            "sustainedForceConfig",
            TestType::Class(SUSTAINED.to_owned()),
        ))
        .structure(
            TestStruct::new(SUSTAINED)
                .field("windToLeanForceRange", TestType::Class("Range".to_owned()))
                .field("windImpulseConfig", TestType::Class(IMPULSE.to_owned())),
        )
        .structure(
            TestStruct::new("Range")
                .field("minimum", TestType::Single)
                .field("maximum", TestType::Single),
        )
        .structure(
            TestStruct::new(IMPULSE)
                .field("enabled", TestType::Bool)
                .field("forceSmoothingDuration", TestType::Single)
                .field("minForceToTriggerImpulse", TestType::Single),
        )
        .structure(TestStruct::new(MOVEMENT_MODIFIERS).field(
            "externalForceModifiers",
            TestType::Class(EXTERNAL.to_owned()),
        ))
        .structure(
            TestStruct::new(EXTERNAL)
                .field("gForce", TestType::Class(MOVEMENT.to_owned()))
                .field("wind", TestType::Class(MOVEMENT.to_owned())),
        )
        .structure(
            TestStruct::new(MOVEMENT)
                .field("forceSmoothDuration", TestType::Single)
                .field("minAngleForSlowdown", TestType::Single)
                .field("maxAngleForSlowdown", TestType::Single)
                .field("minMagnitudeForSlowdown", TestType::Single)
                .field("maxMagnitudeForSlowdown", TestType::Single)
                .field("forceSlowdownSpeedMultiplier", TestType::Single)
                .field("minMagnitudeToDisableSprint", TestType::Single),
        )
}

fn force_reactions() -> TestRecord {
    let range = TestInstance::new("Range")
        .value("minimum", TestValue::Single(10.0))
        .value("maximum", TestValue::Single(24.0));
    let impulse = TestInstance::new(IMPULSE)
        .value("enabled", TestValue::Bool(false))
        .value("forceSmoothingDuration", TestValue::Single(0.4))
        .value("minForceToTriggerImpulse", TestValue::Single(40.0));
    let config = TestInstance::new(SUSTAINED)
        .value("windToLeanForceRange", TestValue::Struct(range))
        .value("windImpulseConfig", TestValue::Struct(impulse));
    TestRecord::new(
        1,
        FORCE_REACTIONS,
        "SActorForceReactionsDef.Fixture",
        "actor/wind.xml",
    )
    .value("sustainedForceConfig", TestValue::Struct(config))
}

fn movement() -> TestRecord {
    let wind = TestInstance::new(MOVEMENT)
        .value("forceSmoothDuration", TestValue::Single(1.0))
        .value("minAngleForSlowdown", TestValue::Single(35.0))
        .value("maxAngleForSlowdown", TestValue::Single(110.0))
        .value("minMagnitudeForSlowdown", TestValue::Single(18.0))
        .value("maxMagnitudeForSlowdown", TestValue::Single(32.0))
        .value("forceSlowdownSpeedMultiplier", TestValue::Single(0.65))
        .value("minMagnitudeToDisableSprint", TestValue::Single(27.0));
    let external = TestInstance::new(EXTERNAL).value("wind", TestValue::Struct(wind));
    TestRecord::new(
        2,
        MOVEMENT_MODIFIERS,
        "ActorMovementModifiers.Fixture",
        "actor/movement.xml",
    )
    .value("externalForceModifiers", TestValue::Struct(external))
}

fn status(builder: DataForgeBuilder) -> DataForgeBuilder {
    builder
        .enumeration("ActorStatType", ["FixtureStat"])
        .enumeration("ActorStatusType", ["FixtureStatus"])
        .enumeration("StatusEffectType", ["FixtureEffect"])
        .structure(
            TestStruct::new(STATUS_EFFECTS).array("actorStats", TestType::Class(STAT.to_owned())),
        )
        .structure(
            TestStruct::new(STAT)
                .field("statType", TestType::Enum("ActorStatType".to_owned()))
                .field(
                    "effectSetup",
                    TestType::StrongPointer(SETUP_BASE.to_owned()),
                ),
        )
        .structure(TestStruct::new(SETUP_BASE))
        .structure(
            TestStruct::new(PRESET)
                .parent(SETUP_BASE)
                .field("other", TestType::Single),
        )
        .structure(
            TestStruct::new(SETUP)
                .parent(SETUP_BASE)
                .array("actorStatuses", TestType::StrongPointer(STATUS.to_owned())),
        )
        .structure(
            TestStruct::new(STATUS)
                .field(
                    "actorStatusType",
                    TestType::Enum("ActorStatusType".to_owned()),
                )
                .array(
                    "statusEffectTriggers",
                    TestType::StrongPointer(TRIGGER.to_owned()),
                ),
        )
}

fn effect_triggers(builder: DataForgeBuilder) -> DataForgeBuilder {
    builder
        .structure(
            TestStruct::new(TRIGGER)
                .field(
                    "statusEffectType",
                    TestType::Enum("StatusEffectType".to_owned()),
                )
                .field("triggerMinThreshold", TestType::Single)
                .field("triggerMaxThreshold", TestType::Single)
                .field("value", TestType::StrongPointer(EFFECT.to_owned())),
        )
        .structure(
            TestStruct::new(MULTIPLE)
                .parent(TRIGGER)
                .field("other", TestType::Bool),
        )
        .structure(TestStruct::new(EFFECT))
        .structure(
            TestStruct::new(DAMAGE)
                .parent(EFFECT)
                .field("effectMin", TestType::Single),
        )
        .structure(
            TestStruct::new(CURVE)
                .parent(DAMAGE)
                .field("baseDamage", TestType::Single)
                .field("minDamage", TestType::Single)
                .field("damageFalloff", TestType::Single),
        )
}

fn effects() -> TestRecord {
    let curve = TestInstance::new(CURVE)
        .value("baseDamage", TestValue::Single(0.5))
        .value("minDamage", TestValue::Single(0.1))
        .value("damageFalloff", TestValue::Single(1.0));
    let triggers = TestValue::Array(vec![
        trigger(MULTIPLE, TestValue::Struct(curve)),
        TestValue::Null,
        trigger(TRIGGER, TestValue::Struct(TestInstance::new(DAMAGE))),
        trigger(TRIGGER, TestValue::Null),
    ]);
    let status = TestInstance::new(STATUS)
        .value("actorStatusType", TestValue::text("FixtureStatus"))
        .value("statusEffectTriggers", triggers);
    let setup = TestInstance::new(SETUP).value(
        "actorStatuses",
        TestValue::Array(vec![TestValue::Null, TestValue::Struct(status)]),
    );
    let statistics = TestValue::Array(vec![
        stat(TestValue::Null),
        stat(TestValue::Struct(TestInstance::new(PRESET))),
        stat(TestValue::Struct(setup)),
    ]);
    TestRecord::new(
        3,
        STATUS_EFFECTS,
        "ActorStatusComponent.Fixture",
        "actor/status.xml",
    )
    .value("actorStats", statistics)
}

fn stat(setup: TestValue) -> TestValue {
    TestValue::Struct(
        TestInstance::new(STAT)
            .value("statType", TestValue::text("FixtureStat"))
            .value("effectSetup", setup),
    )
}

fn trigger(kind: &str, value: TestValue) -> TestValue {
    TestValue::Struct(
        TestInstance::new(kind)
            .value("statusEffectType", TestValue::text("FixtureEffect"))
            .value("triggerMinThreshold", TestValue::Single(-0.0))
            .value("triggerMaxThreshold", TestValue::Single(1.0))
            .value("value", value),
    )
}
