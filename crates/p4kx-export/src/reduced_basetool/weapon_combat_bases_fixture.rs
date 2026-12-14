// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};

const ENTITY: &str = "EntityClassDefinition";
const COMPONENT: &str = "DataForgeComponentParams";
const WEAPON: &str = "SCItemWeaponComponentParams";
const ATTACHABLE: &str = "SAttachableComponentParams";
const ITEM: &str = "SItemDefinition";
const CONTAINER: &str = "SAmmoContainerComponentParams";
const SECONDARY: &str = "SSecondaryAmmoContainerParams";
const ACTION: &str = "SWeaponActionParams";
const BURST: &str = "SWeaponActionFireBurstParams";
const RAPID: &str = "SWeaponActionFireRapidParams";
const CHARGED: &str = "SWeaponActionFireChargedParams";
const CONDITIONAL: &str = "SWeaponActionConditionParams";
const DYNAMIC: &str = "SWeaponActionDynamicConditionParams";
const BRANCH: &str = "SConditionalWeaponAction";
const MODIFIER: &str = "SWeaponStats";
const LAUNCHER: &str = "SLauncherBase";
const PROJECTILE: &str = "SProjectileLauncher";
const AMMO: &str = "AmmoParams";
const AMMO_GUID: u128 = 0x5171;

pub(super) fn database() -> Vec<u8> {
    let builder = DataForgeBuilder::new()
        .version(8)
        .enumeration("FixtureItemType", ["WeaponGun"])
        .structure(TestStruct::new(ENTITY).array("Components", pointer(COMPONENT)))
        .structure(TestStruct::new(COMPONENT))
        .structure(
            TestStruct::new(ATTACHABLE)
                .parent(COMPONENT)
                .field("AttachDef", TestType::Class(ITEM.into())),
        )
        .structure(TestStruct::new(ITEM).field("Type", TestType::Enum("FixtureItemType".into())))
        .structure(
            TestStruct::new(WEAPON)
                .parent(COMPONENT)
                .array("fireActions", pointer(ACTION))
                .field("ammoContainerRecord", reference(ENTITY))
                .array("secondaryAmmoContainers", TestType::Class(SECONDARY.into()))
                .field("ShouldIgnorePrimaryAmmoContainer", TestType::Bool),
        )
        .structure(TestStruct::new(SECONDARY).field("ammoContainerRecord", reference(ENTITY)))
        .structure(
            TestStruct::new(CONTAINER)
                .parent(COMPONENT)
                .field("ammoParamsRecord", reference(AMMO))
                .field("secondaryAmmoParamsRecord", reference(AMMO)),
        );
    actions(projectile(builder))
        .record(ammo())
        .record(owner())
        .build()
}

fn actions(builder: DataForgeBuilder) -> DataForgeBuilder {
    let mut builder = builder
        .structure(TestStruct::new(ACTION))
        .structure(TestStruct::new(BRANCH).field("weaponAction", pointer(ACTION)))
        .structure(TestStruct::new(MODIFIER).field("damageMultiplier", TestType::Single))
        .structure(
            TestStruct::new(CHARGED)
                .parent(ACTION)
                .field("chargeTime", TestType::Single)
                .field("fireOnlyOnFullCharge", TestType::Bool)
                .field("maxChargeModifier", TestType::Class(MODIFIER.into()))
                .field("weaponAction", pointer(ACTION)),
        );
    for kind in [CONDITIONAL, DYNAMIC] {
        builder = builder.structure(
            TestStruct::new(kind)
                .parent(ACTION)
                .array("conditionalWeaponActions", TestType::Class(BRANCH.into()))
                .field("defaultWeaponAction", pointer(ACTION)),
        );
    }
    let shot = |name| {
        TestStruct::new(name)
            .parent(ACTION)
            .field("fireRate", TestType::Int32)
            .field("launchParams", pointer(LAUNCHER))
    };
    builder.structure(shot(RAPID)).structure(
        shot(BURST)
            .field("shotCount", TestType::UInt8)
            .field("cooldownTime", TestType::Single),
    )
}

fn projectile(builder: DataForgeBuilder) -> DataForgeBuilder {
    builder
        .enumeration("EProjectileType", ["Primary", "Secondary"])
        .structure(TestStruct::new(LAUNCHER))
        .structure(
            TestStruct::new(PROJECTILE)
                .parent(LAUNCHER)
                .field("projectileType", TestType::Enum("EProjectileType".into()))
                .field("pelletCount", TestType::Int32)
                .field("damageMultiplier", TestType::Single),
        )
        .structure(
            TestStruct::new(AMMO)
                .field("speed", TestType::Single)
                .field("lifetime", TestType::Single)
                .field("projectileParams", pointer("ProjectileParams")),
        )
        .structure(TestStruct::new("ProjectileParams"))
        .structure(
            TestStruct::new("BulletProjectileParams")
                .parent("ProjectileParams")
                .field("damage", pointer("DamageBase")),
        )
        .structure(TestStruct::new("DamageBase"))
        .structure(
            TestStruct::new("DamageInfo")
                .parent("DamageBase")
                .field("DamageEnergy", TestType::Single),
        )
}

fn ammo() -> TestRecord {
    let info = TestInstance::new("DamageInfo").value("DamageEnergy", TestValue::Single(6.0));
    let bullet =
        TestInstance::new("BulletProjectileParams").value("damage", TestValue::Struct(info));
    TestRecord::new(
        AMMO_GUID,
        AMMO,
        "AmmoParams.ModeFixture",
        "libs/foundry/records/ammoparams/fixture/mode.xml",
    )
    .value("speed", TestValue::Single(10.0))
    .value("lifetime", TestValue::Single(2.5))
    .value("projectileParams", TestValue::Struct(bullet))
}

fn owner() -> TestRecord {
    let item = TestInstance::new(ITEM).value("Type", TestValue::text("WeaponGun"));
    let attachable = TestInstance::new(ATTACHABLE).value("AttachDef", TestValue::Struct(item));
    let actions = vec![
        TestValue::Null,
        TestValue::Struct(burst("Primary", 3)),
        TestValue::Struct(charge()),
        TestValue::Struct(condition()),
        TestValue::Struct(burst("Secondary", 0)),
    ];
    let weapon = TestInstance::new(WEAPON)
        .value("fireActions", TestValue::Array(actions))
        .value("ammoContainerRecord", TestValue::Null)
        .value("secondaryAmmoContainers", TestValue::Array(Vec::new()))
        .value("ShouldIgnorePrimaryAmmoContainer", TestValue::Bool(false));
    let container = TestInstance::new(CONTAINER)
        .value("ammoParamsRecord", TestValue::Reference(AMMO_GUID))
        .value("secondaryAmmoParamsRecord", TestValue::Null);
    TestRecord::new(
        0x5172,
        ENTITY,
        "EntityClassDefinition.ModeFixture",
        "libs/foundry/records/entities/scitem/fixture/mode.xml",
    )
    .value(
        "Components",
        TestValue::Array(vec![
            TestValue::Struct(attachable),
            TestValue::Struct(weapon),
            TestValue::Struct(container),
        ]),
    )
}

fn charge() -> TestInstance {
    let modifier = TestInstance::new(MODIFIER).value("damageMultiplier", TestValue::Single(0.0));
    TestInstance::new(CHARGED)
        .value("chargeTime", TestValue::Single(2.25))
        .value("fireOnlyOnFullCharge", TestValue::Bool(false))
        .value("maxChargeModifier", TestValue::Struct(modifier))
        .value("weaponAction", TestValue::Struct(shot(RAPID, "Primary")))
}

fn condition() -> TestInstance {
    let entry = |child| TestValue::Struct(TestInstance::new(BRANCH).value("weaponAction", child));
    let nested = TestInstance::new(DYNAMIC)
        .value("conditionalWeaponActions", TestValue::Array(Vec::new()))
        .value(
            "defaultWeaponAction",
            TestValue::Struct(burst("Primary", 5)),
        );
    let branches = vec![
        entry(TestValue::Struct(shot(RAPID, "Primary"))),
        entry(TestValue::Null),
        entry(TestValue::Struct(nested)),
    ];
    TestInstance::new(CONDITIONAL)
        .value("conditionalWeaponActions", TestValue::Array(branches))
        .value(
            "defaultWeaponAction",
            TestValue::Struct(shot(RAPID, "Primary")),
        )
}

fn burst(role: &str, count: u8) -> TestInstance {
    shot(BURST, role)
        .value("shotCount", TestValue::UInt8(count))
        .value("cooldownTime", TestValue::Single(0.75))
}

fn shot(kind: &str, role: &str) -> TestInstance {
    let launcher = TestInstance::new(PROJECTILE)
        .value("projectileType", TestValue::text(role))
        .value("pelletCount", TestValue::Int32(2))
        .value("damageMultiplier", TestValue::Single(0.5));
    TestInstance::new(kind)
        .value("fireRate", TestValue::Int32(120))
        .value("launchParams", TestValue::Struct(launcher))
}

fn pointer(name: &str) -> TestType {
    TestType::StrongPointer(name.to_owned())
}

fn reference(name: &str) -> TestType {
    TestType::ReferenceTo(name.to_owned())
}
