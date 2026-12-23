// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};

const ENTITY: &str = "EntityClassDefinition";
const COMPONENT: &str = "DataForgeComponentParams";
const WEAPON: &str = "SCItemWeaponComponentParams";
const REGEN: &str = "SWeaponRegenConsumerParams";
const REGEN_FIELDS: [&str; 7] = [
    "initialRegenPerSec",
    "maxRegenPerSec",
    "requestedRegenPerSec",
    "maxAmmoLoad",
    "requestedAmmoLoad",
    "regenerationCooldown",
    "regenerationCostPerBullet",
];
const ACTION: &str = "SWeaponActionParams";
const RAPID: &str = "SWeaponActionFireRapidParams";
const BURST: &str = "SWeaponActionFireBurstParams";
const BEAM: &str = "SWeaponActionFireBeamParams";
const TRACTOR: &str = "SWeaponActionFireTractorBeamParams";
const MINING: &str = "SWeaponActionMiningParams";
const GATHERING: &str = "SWeaponActionGatheringBeamParams";
const HEALING: &str = "SWeaponActionFireHealingBeamParams";
const REPAIR: &str = "SWeaponActionFireSalvageRepairParams";
const TOGGLE: &str = "SWeaponActionToggleParams";
const PARALLEL: &str = "SWeaponActionParallelParams";
const SEQUENCE: &str = "SWeaponActionSequenceParams";
const ENTRY: &str = "SWeaponSequenceEntryParams";
const AIM: &str = "SWeaponActionAimSimpleParams";
const DAMAGE: &str = "DamageBase";
const INFO: &str = "DamageInfo";

#[derive(Clone, Copy)]
pub(super) enum Ranges {
    Present,
    Absent,
    WrongType,
}

fn beam(ranges: Ranges) -> (TestStruct, TestValue) {
    let schema = TestStruct::new(BEAM)
        .parent(ACTION)
        .field("hitType", TestType::String)
        .field("damagePerSecond", pointer(DAMAGE));
    let instance = TestInstance::new(BEAM)
        .value("hitType", TestValue::text("Laser"))
        .value(
            "damagePerSecond",
            TestValue::Struct(
                TestInstance::new(INFO).value("DamageEnergy", TestValue::Single(12.5)),
            ),
        );
    let (schema, instance) = match ranges {
        Ranges::Present => (
            schema
                .field("fullDamageRange", TestType::Single)
                .field("zeroDamageRange", TestType::Single),
            instance
                .value("fullDamageRange", TestValue::Single(0.0))
                .value("zeroDamageRange", TestValue::Single(23.5)),
        ),
        Ranges::Absent => (schema, instance),
        Ranges::WrongType => (
            schema.field("zeroDamageRange", TestType::String),
            instance.value("zeroDamageRange", TestValue::text("invalid")),
        ),
    };
    (schema, TestValue::Struct(instance))
}

pub(super) fn database(ranges: Ranges) -> Vec<u8> {
    let (schema, action) = beam(ranges);
    with_tools(with_actions(
        DataForgeBuilder::new()
            .version(8)
            .structure(TestStruct::new(ENTITY).array("Components", pointer(COMPONENT)))
            .structure(TestStruct::new(COMPONENT))
            .structure(
                TestStruct::new(WEAPON)
                    .parent(COMPONENT)
                    .field("weaponRegenConsumerParams", pointer(REGEN))
                    .array("fireActions", pointer(ACTION))
                    .field("aimAction", pointer(ACTION)),
            )
            .structure(
                REGEN_FIELDS
                    .into_iter()
                    .fold(TestStruct::new(REGEN), |schema, name| {
                        schema.field(name, TestType::Single)
                    }),
            )
            .structure(schema)
            .structure(TestStruct::new(DAMAGE))
            .structure(
                TestStruct::new(INFO)
                    .parent(DAMAGE)
                    .field("DamageEnergy", TestType::Single),
            )
            .structure(tractor_schema()),
    ))
    .record(
        TestRecord::new(
            0x1177,
            ENTITY,
            "EntityClassDefinition.FixtureWeapon",
            "libs/foundry/records/entities/scitem/fixture/weapon.xml",
        )
        .value(
            "Components",
            TestValue::Array(vec![primary(action), secondary()]),
        ),
    )
    .build()
}

fn with_actions(builder: DataForgeBuilder) -> DataForgeBuilder {
    builder
        .structure(TestStruct::new(ACTION))
        .enumeration("ESequenceMode", ["Automatically"])
        .enumeration("EDelayUnit", ["RPM", "Seconds"])
        .structure(
            TestStruct::new(SEQUENCE)
                .parent(ACTION)
                .field("mode", TestType::Enum("ESequenceMode".into()))
                .array("sequenceEntries", TestType::Class(ENTRY.into())),
        )
        .structure(
            TestStruct::new(ENTRY)
                .field("delay", TestType::Single)
                .field("unit", TestType::Enum("EDelayUnit".into()))
                .field("repetitions", TestType::Int32)
                .field("weaponAction", pointer(ACTION)),
        )
        .structure(
            TestStruct::new(RAPID)
                .parent(ACTION)
                .field("fireDuringSpinUp", TestType::Bool)
                .field("spinUpTime", TestType::Single)
                .field("spinDownTime", TestType::Single)
                .field("heatPerShot", TestType::Single)
                .field("fireRate", TestType::Int32),
        )
        .structure(
            TestStruct::new(BURST)
                .parent(ACTION)
                .field("heatPerShot", TestType::Single)
                .field("fireRate", TestType::Int32),
        )
        .structure(TestStruct::new(AIM).parent(ACTION))
        .structure(
            TestStruct::new(TOGGLE)
                .parent(ACTION)
                .field("weaponAction", pointer(ACTION)),
        )
        .structure(
            TestStruct::new(PARALLEL)
                .parent(ACTION)
                .array("weaponActions", pointer(ACTION)),
        )
}

fn with_tools(builder: DataForgeBuilder) -> DataForgeBuilder {
    builder
        .structure(
            TestStruct::new(MINING)
                .parent(ACTION)
                .field("scanningAlwaysActive", TestType::Bool),
        )
        .structure(
            TestStruct::new(GATHERING)
                .parent(ACTION)
                .field("collectionRate", TestType::Single),
        )
        .structure(
            TestStruct::new(HEALING)
                .parent(ACTION)
                .field("hitType", TestType::String)
                .field("mSCUPerSec", TestType::Single),
        )
        .structure(
            TestStruct::new(REPAIR)
                .parent(ACTION)
                .field("maxHealthRepairRate", TestType::Single),
        )
}

fn secondary() -> TestValue {
    weapon(vec![
        rate(BURST, 60),
        TestValue::Struct(
            TestInstance::new(MINING).value("scanningAlwaysActive", TestValue::Bool(false)),
        ),
        TestValue::Struct(
            TestInstance::new(GATHERING).value("collectionRate", TestValue::Single(2.5)),
        ),
        TestValue::Struct(
            TestInstance::new(HEALING)
                .value("hitType", TestValue::text("Heal"))
                .value("mSCUPerSec", TestValue::Single(0.5)),
        ),
        TestValue::Struct(
            TestInstance::new(REPAIR).value("maxHealthRepairRate", TestValue::Single(0.0)),
        ),
    ])
}

#[must_use]
fn sequence() -> TestValue {
    let entry = |delay, unit, count, action| {
        TestValue::Struct(
            TestInstance::new(ENTRY)
                .value("delay", TestValue::Single(delay))
                .value("unit", TestValue::text(unit))
                .value("repetitions", TestValue::Int32(count))
                .value("weaponAction", action),
        )
    };
    let entries = vec![
        entry(750.0, "RPM", 2, rate(RAPID, 500)),
        entry(0.25, "Seconds", 1, rate(RAPID, 600)),
        entry(0.0, "Seconds", -1, TestValue::Null),
    ];
    TestValue::Struct(
        TestInstance::new(SEQUENCE)
            .value("mode", TestValue::text("Automatically"))
            .value("sequenceEntries", TestValue::Array(entries)),
    )
}

fn primary(beam: TestValue) -> TestValue {
    let parallel = TestValue::Struct(TestInstance::new(PARALLEL).value(
        "weaponActions",
        TestValue::Array(vec![beam, TestValue::Null, rate(RAPID, 300)]),
    ));
    let regen = REGEN_FIELDS
        .into_iter()
        .zip(0_u8..)
        .fold(TestInstance::new(REGEN), |value, (name, index)| {
            value.value(name, TestValue::Single(f32::from(index)))
        });
    let toggle = TestValue::Struct(TestInstance::new(TOGGLE).value("weaponAction", tractor()));
    TestValue::Struct(
        TestInstance::new(WEAPON)
            .value("weaponRegenConsumerParams", TestValue::Struct(regen))
            .value(
                "fireActions",
                TestValue::Array(vec![rate(RAPID, 540), toggle, parallel, sequence()]),
            )
            .value("aimAction", TestValue::Struct(TestInstance::new(AIM))),
    )
}

fn tractor_schema() -> TestStruct {
    tractor_values().iter().fold(
        TestStruct::new(TRACTOR).parent(ACTION),
        |schema, (key, _)| schema.field(*key, TestType::Single),
    )
}

fn tractor() -> TestValue {
    TestValue::Struct(
        tractor_values()
            .iter()
            .fold(TestInstance::new(TRACTOR), |value, (key, number)| {
                value.value(*key, TestValue::Single(*number))
            }),
    )
}

fn tractor_values() -> [(&'static str, f32); 7] {
    [
        ("minForce", 100.0),
        ("maxForce", 5000.0),
        ("minDistance", 1.0),
        ("maxDistance", 100.0),
        ("fullStrengthDistance", 33.0),
        ("maxVolume", 12.0),
        ("maxAngle", 5.0),
    ]
}

fn rate(kind: &str, rate: i32) -> TestValue {
    let shot = TestInstance::new(kind)
        .value("fireRate", TestValue::Int32(rate))
        .value("heatPerShot", TestValue::Single(1.25));
    TestValue::Struct(if kind == RAPID {
        shot.value("fireDuringSpinUp", TestValue::Bool(false))
            .value("spinUpTime", TestValue::Single(0.5))
            .value("spinDownTime", TestValue::Single(0.75))
    } else {
        shot
    })
}

fn weapon(actions: Vec<TestValue>) -> TestValue {
    TestValue::Struct(TestInstance::new(WEAPON).value("fireActions", TestValue::Array(actions)))
}

fn pointer(name: &str) -> TestType {
    TestType::StrongPointer(name.to_owned())
}
