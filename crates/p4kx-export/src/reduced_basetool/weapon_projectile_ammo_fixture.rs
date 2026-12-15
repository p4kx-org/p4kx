// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};

pub(super) const PRIMARY: u128 = 0x0117_7c01;
pub(super) const SECONDARY: u128 = 0x0117_7c02;
pub(super) const DIRECT: u128 = 0x0117_7c03;
pub(super) const LINKED: u128 = 0x0117_7c04;
pub(super) const DANGLING: u128 = 0x0117_7c05;
pub(super) const MAGAZINE: u128 = 0x0117_7c06;
const MISSING: u128 = 0x0117_7c07;
pub(super) const NESTED: u128 = 0x0117_7c08;
pub(super) const DEFAULT: u128 = 0x0117_7c09;
pub(super) const EMPTY: u128 = 0x0117_7c0a;
pub(super) const SAME: u128 = 0x0117_7c0b;
pub(super) const CONFLICT: u128 = 0x0117_7c0c;
pub(super) const ALTERNATE: u128 = 0x0117_7c0d;
pub(super) const TOOL: u128 = 0x0117_7c0e;
pub(super) const CONDITIONAL_TOOL: u128 = 0x0117_7c0f;
pub(super) const MISSING_TARGET: u128 = 0x0117_7c10;
pub(super) const AMBIGUOUS_TARGET: u128 = 0x0117_7c11;
pub(super) const MULTIPLE_CONTAINERS: u128 = 0x0117_7c12;
pub(super) const COMPETING_TOOL: u128 = 0x0117_7c13;
pub(super) const PRIMARY_TOOL: u128 = 0x0117_7c14;
const PORTS: &str = "SItemPortContainerComponentParams";
const PORT: &str = "SItemPortDef";
const DEFAULT_ITEM: &str = "SItemPortDefaultItemDef";
const CONDITION: &str = "SWeaponConditionBase";
const ENTITY: &str = "EntityClassDefinition";
const COMPONENT: &str = "DataForgeComponentParams";
const WEAPON: &str = "SCItemWeaponComponentParams";
const CONTAINER: &str = "SAmmoContainerComponentParams";
const SECONDARY_CONTAINER: &str = "SSecondaryAmmoContainerParams";
const ATTACHABLE: &str = "SAttachableComponentParams";
const ATTACHMENT: &str = "SItemDefinition";
const AMMO: &str = "AmmoParams";
const ACTION: &str = "SWeaponActionParams";
const RAPID: &str = "SWeaponActionFireRapidParams";
const PARALLEL: &str = "SWeaponActionParallelParams";
const SEQUENCE: &str = "SWeaponActionSequenceParams";
const ENTRY: &str = "SWeaponSequenceEntryParams";
const LAUNCHER: &str = "SLauncherBase";
const PROJECTILE: &str = "SProjectileLauncher";

pub(super) fn database() -> Vec<u8> {
    tool_types(action_types(component_types(
        DataForgeBuilder::new().version(8),
    )))
    .structure(TestStruct::new(AMMO))
    .record(ammo(PRIMARY, "fixture_primary"))
    .record(ammo(SECONDARY, "fixture_secondary"))
    .record(weapon(DIRECT, "direct", "Primary", None))
    .record(weapon(LINKED, "linked", "Secondary", Some(MAGAZINE)))
    .record(weapon(DANGLING, "dangling", "Primary", Some(MISSING)))
    .record(nested())
    .record(owner(DEFAULT, "default", Vec::new(), Some(MAGAZINE), false))
    .record(owner(EMPTY, "empty", Vec::new(), None, false))
    .record(owner(
        SAME,
        "same",
        vec![action("Primary")],
        Some(MAGAZINE),
        true,
    ))
    .record(owner(
        CONFLICT,
        "conflict",
        vec![action("Primary")],
        Some(ALTERNATE),
        true,
    ))
    .record(tool(TOOL, "tool", MAGAZINE, ALTERNATE))
    .record(tool(MISSING_TARGET, "missing", MISSING, MISSING))
    .record(tool(
        AMBIGUOUS_TARGET,
        "ambiguous",
        MULTIPLE_CONTAINERS,
        MULTIPLE_CONTAINERS,
    ))
    .record(conditional_tool())
    .record(tool(PRIMARY_TOOL, "primary_tool", MAGAZINE, MAGAZINE))
    .record(owner(
        COMPETING_TOOL,
        "competing",
        Vec::new(),
        Some(ALTERNATE),
        true,
    ))
    .record(entity(
        MULTIPLE_CONTAINERS,
        "multiple",
        vec![attachable(), container(PRIMARY), container(SECONDARY)],
    ))
    .record(entity(
        ALTERNATE,
        "alternate",
        vec![attachable(), container(SECONDARY)],
    ))
    .record(entity(
        MAGAZINE,
        "magazine",
        vec![TestValue::Null, container(PRIMARY)],
    ))
    .build()
}

fn component_types(builder: DataForgeBuilder) -> DataForgeBuilder {
    builder
        .enumeration("FixtureItemType", ["WeaponGun"])
        .structure(TestStruct::new(ENTITY).array("Components", pointer(COMPONENT)))
        .structure(TestStruct::new(COMPONENT))
        .structure(
            TestStruct::new(WEAPON)
                .parent(COMPONENT)
                .array("fireActions", pointer(ACTION))
                .field("aimAction", pointer(ACTION))
                .field("ammoContainerRecord", reference(ENTITY))
                .array(
                    "secondaryAmmoContainers",
                    TestType::Class(SECONDARY_CONTAINER.into()),
                )
                .field("ShouldIgnorePrimaryAmmoContainer", TestType::Bool),
        )
        .structure(
            TestStruct::new(SECONDARY_CONTAINER)
                .field("ammoContainerRecord", reference(ENTITY))
                .field("condition", pointer(CONDITION)),
        )
        .structure(
            TestStruct::new(CONTAINER)
                .parent(COMPONENT)
                .field("ammoParamsRecord", reference(AMMO))
                .field("secondaryAmmoParamsRecord", reference(AMMO)),
        )
        .structure(
            TestStruct::new(ATTACHABLE)
                .parent(COMPONENT)
                .field("AttachDef", TestType::Class(ATTACHMENT.into())),
        )
        .structure(
            TestStruct::new(ATTACHMENT).field("Type", TestType::Enum("FixtureItemType".into())),
        )
}

fn tool_types(builder: DataForgeBuilder) -> DataForgeBuilder {
    builder
        .structure(TestStruct::new(CONDITION).field("enabled", TestType::Bool))
        .structure(
            TestStruct::new(PORTS)
                .parent(COMPONENT)
                .array("Ports", TestType::Class(PORT.into())),
        )
        .structure(
            TestStruct::new(PORT)
                .field("Name", TestType::String)
                .field("defaultItem", TestType::Class(DEFAULT_ITEM.into())),
        )
        .structure(TestStruct::new(DEFAULT_ITEM).field("entityClass", reference(ENTITY)))
}

fn action_types(builder: DataForgeBuilder) -> DataForgeBuilder {
    builder
        .enumeration("EProjectileType", ["Primary", "Secondary"])
        .structure(TestStruct::new(ACTION))
        .structure(
            TestStruct::new(PARALLEL)
                .parent(ACTION)
                .array("weaponActions", pointer(ACTION)),
        )
        .structure(
            TestStruct::new(SEQUENCE)
                .parent(ACTION)
                .array("sequenceEntries", TestType::Class(ENTRY.to_owned())),
        )
        .structure(TestStruct::new(ENTRY).field("weaponAction", pointer(ACTION)))
        .structure(TestStruct::new(LAUNCHER))
        .structure(
            TestStruct::new(RAPID)
                .parent(ACTION)
                .field("launchParams", pointer(LAUNCHER)),
        )
        .structure(
            TestStruct::new(PROJECTILE)
                .parent(LAUNCHER)
                .field("projectileType", TestType::Enum("EProjectileType".into())),
        )
}

fn pointer(target: &str) -> TestType {
    TestType::StrongPointer(target.to_owned())
}

fn reference(target: &str) -> TestType {
    TestType::ReferenceTo(target.to_owned())
}

fn ammo(guid: u128, name: &str) -> TestRecord {
    TestRecord::new(
        guid,
        AMMO,
        format!("{AMMO}.{name}"),
        format!("libs/foundry/records/ammoparams/fixture/{name}.xml"),
    )
}

fn entity(guid: u128, name: &str, components: Vec<TestValue>) -> TestRecord {
    TestRecord::new(
        guid,
        ENTITY,
        format!("{ENTITY}.{name}"),
        format!("libs/foundry/records/entities/scitem/fixture/{name}.xml"),
    )
    .value("Components", TestValue::Array(components))
}

fn weapon(guid: u128, name: &str, role: &str, linked: Option<u128>) -> TestRecord {
    owner(guid, name, vec![action(role)], linked, linked.is_none())
}

fn action(role: &str) -> TestValue {
    let launch = TestInstance::new(PROJECTILE).value("projectileType", TestValue::text(role));
    TestValue::Struct(TestInstance::new(RAPID).value("launchParams", TestValue::Struct(launch)))
}

fn nested() -> TestRecord {
    let parallel = TestValue::Struct(TestInstance::new(PARALLEL).value(
        "weaponActions",
        TestValue::Array(vec![
            action("Secondary"),
            TestValue::Null,
            action("Primary"),
        ]),
    ));
    let entry = TestValue::Struct(TestInstance::new(ENTRY).value("weaponAction", parallel));
    let sequence = TestValue::Struct(
        TestInstance::new(SEQUENCE).value("sequenceEntries", TestValue::Array(vec![entry])),
    );
    owner(
        NESTED,
        "nested",
        vec![TestValue::Null, sequence],
        Some(MAGAZINE),
        false,
    )
}

fn owner(
    guid: u128,
    name: &str,
    actions: Vec<TestValue>,
    linked: Option<u128>,
    own: bool,
) -> TestRecord {
    let mut components = vec![
        attachable(),
        declaration(actions, linked, Vec::new(), false),
    ];
    if own {
        components.push(container(PRIMARY));
    }
    entity(guid, name, components)
}

fn attachable() -> TestValue {
    let attached = TestInstance::new(ATTACHMENT).value("Type", TestValue::text("WeaponGun"));
    TestValue::Struct(TestInstance::new(ATTACHABLE).value("AttachDef", TestValue::Struct(attached)))
}

fn declaration(
    actions: Vec<TestValue>,
    linked: Option<u128>,
    secondary: Vec<TestValue>,
    ignore_primary: bool,
) -> TestValue {
    TestValue::Struct(
        TestInstance::new(WEAPON)
            .value("fireActions", TestValue::Array(actions))
            .value("aimAction", action("Primary"))
            .value(
                "ammoContainerRecord",
                linked.map_or(TestValue::Null, TestValue::Reference),
            )
            .value("secondaryAmmoContainers", TestValue::Array(secondary))
            .value(
                "ShouldIgnorePrimaryAmmoContainer",
                TestValue::Bool(ignore_primary),
            ),
    )
}

fn tool(guid: u128, name: &str, ignored: u128, mounted: u128) -> TestRecord {
    entity(
        guid,
        name,
        vec![
            attachable(),
            declaration(Vec::new(), Some(ignored), Vec::new(), true),
            ports(mounted),
        ],
    )
}

fn ports(mounted: u128) -> TestValue {
    let empty = TestInstance::new(PORT).value("Name", TestValue::text("unused"));
    let default =
        TestInstance::new(DEFAULT_ITEM).value("entityClass", TestValue::Reference(mounted));
    let occupied = TestInstance::new(PORT)
        .value("Name", TestValue::text("module"))
        .value("defaultItem", TestValue::Struct(default));
    let ports = TestInstance::new(PORTS).value(
        "Ports",
        TestValue::Array(vec![TestValue::Struct(empty), TestValue::Struct(occupied)]),
    );
    TestValue::Struct(ports)
}

fn conditional_tool() -> TestRecord {
    let slot = |magazine, condition| {
        TestValue::Struct(
            TestInstance::new(SECONDARY_CONTAINER)
                .value("ammoContainerRecord", TestValue::Reference(magazine))
                .value("condition", condition),
        )
    };
    let condition = TestInstance::new(CONDITION).value("enabled", TestValue::Bool(false));
    let secondary = vec![
        slot(ALTERNATE, TestValue::Struct(condition)),
        slot(MAGAZINE, TestValue::Null),
        slot(ALTERNATE, TestValue::Null),
    ];
    entity(
        CONDITIONAL_TOOL,
        "conditional",
        vec![
            attachable(),
            declaration(Vec::new(), None, secondary, false),
            ports(MAGAZINE),
        ],
    )
}

fn container(primary: u128) -> TestValue {
    TestValue::Struct(
        TestInstance::new(CONTAINER)
            .value("ammoParamsRecord", TestValue::Reference(primary))
            .value("secondaryAmmoParamsRecord", TestValue::Reference(SECONDARY)),
    )
}
