// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};

pub(crate) const SHARED_TEXT: &str = "fixture_item_shared";
pub(crate) const SHORT_NAME: &str = "fixture_item_short";
pub(crate) const DISPLAY_NAME: &str = "fixture_item_display";
pub(crate) const DISPLAY_TYPE: &str = "fixture_item_type";
const OWNER: &str = "EntityClassDefinition";
const COMPONENT: &str = "DataForgeComponentParams";
const ATTACHMENT: &str = "SAttachableComponentParams";
const ATTACH_DEF: &str = "SItemDefinition";
const LOCALE: &str = "SCItemLocalization";
const PHYSICS: &str = "SEntityPhysicsControllerParams";
const RIGID: &str = "SEntityRigidPhysicsControllerParams";
const PURCHASE: &str = "SCItemPurchasableParams";
const MAKER: &str = "SCItemManufacturer";
const HIGH: u128 = 0x1177_9005;
const LOW: u128 = 0x1177_9002;
const MAKER_GUID: u128 = 0x1177_9006;

pub(crate) fn database() -> DataForgeBuilder {
    schema(TestType::ReferenceTo(MAKER.to_owned()))
        .record(item(
            HIGH,
            "FixtureFirst",
            vec![
                TestValue::Null,
                attachment(2, TestValue::Reference(MAKER_GUID), locale(SHORT_NAME)),
                physics(),
                attachment(-3, TestValue::Reference(0), TestValue::text("")),
                purchase(),
            ],
        ))
        .record(item(LOW, "FixtureLowerGuid", vec![purchase()]))
        .record(item(
            HIGH,
            "FixtureAlias",
            vec![attachment(
                5,
                TestValue::Reference(MAKER_GUID),
                locale("LOC_EMPTY"),
            )],
        ))
        .record(manufacturer("FixturePrimary", "PRIM"))
        .record(manufacturer("FixtureAlias", "ALIAS"))
}

pub(crate) fn authored_manufacturer() -> DataForgeBuilder {
    schema(TestType::String).record(item(
        HIGH,
        "FixtureManufacturerText",
        vec![attachment(2, TestValue::text("PRIM"), locale(SHORT_NAME))],
    ))
}

pub(super) fn cargo() -> DataForgeBuilder {
    let standard = TestInstance::new("SStandardCargoUnit")
        .value("standardCargoUnits", TestValue::Single(32.0));
    let micro = TestInstance::new("SMicroCargoUnit").value("microSCU", TestValue::Int32(125));
    let components = vec![
        container("Cargo", TestValue::Struct(standard)),
        container("CargoGrid", TestValue::Null),
        container("Cargo", TestValue::Struct(micro)),
        container("Cargo", TestValue::Null),
    ];
    component_schema()
        .structure(
            TestStruct::new(ATTACH_DEF)
                .field("Type", TestType::String)
                .field(
                    "inventoryOccupancyVolume",
                    TestType::StrongPointer("SBaseCargoUnit".into()),
                )
                .field("inventoryOccupancyDimensions", class("Vec3")),
        )
        .structure(TestStruct::new("SBaseCargoUnit"))
        .structure(
            TestStruct::new("SStandardCargoUnit")
                .parent("SBaseCargoUnit")
                .field("standardCargoUnits", TestType::Single),
        )
        .structure(
            TestStruct::new("SMicroCargoUnit")
                .parent("SBaseCargoUnit")
                .field("microSCU", TestType::Int32),
        )
        .structure(
            TestStruct::new("Vec3")
                .field("x", TestType::Single)
                .field("y", TestType::Single)
                .field("z", TestType::Single),
        )
        .record(item(HIGH, "FixtureCargo", components))
}

pub(super) fn malformed_cargo() -> DataForgeBuilder {
    let definition = TestInstance::new(ATTACH_DEF)
        .value("Type", TestValue::text("Cargo"))
        .value("inventoryOccupancyVolume", TestValue::text("32"));
    component_schema()
        .structure(
            TestStruct::new(ATTACH_DEF)
                .field("Type", TestType::String)
                .field("inventoryOccupancyVolume", TestType::String),
        )
        .record(item(
            HIGH,
            "FixtureMalformedCargo",
            vec![attached(definition)],
        ))
}

fn container(kind: &str, volume: TestValue) -> TestValue {
    let dimensions = TestInstance::new("Vec3")
        .value("x", TestValue::Single(2.5))
        .value("y", TestValue::Single(10.0))
        .value("z", TestValue::Single(2.5));
    let definition = TestInstance::new(ATTACH_DEF)
        .value("Type", TestValue::text(kind))
        .value("inventoryOccupancyVolume", volume)
        .value(
            "inventoryOccupancyDimensions",
            TestValue::Struct(dimensions),
        );
    attached(definition)
}

fn attached(definition: TestInstance) -> TestValue {
    TestValue::Struct(
        TestInstance::new(ATTACHMENT).value("AttachDef", TestValue::Struct(definition)),
    )
}

fn component_schema() -> DataForgeBuilder {
    attachment_schema(class(ATTACH_DEF))
}

pub(crate) fn declaration_parts() -> DataForgeBuilder {
    const DERIVED: &str = "DerivedAttachment";
    const UNRELATED: &str = "UnrelatedAttachment";
    let direct =
        || attached(TestInstance::new(ATTACH_DEF).value("Type", TestValue::text("FixtureType")));
    let empty =
        TestValue::Struct(TestInstance::new(ATTACHMENT).value("AttachDef", TestValue::Null));
    attachment_schema(TestType::StrongPointer(ATTACH_DEF.to_owned()))
        .enumeration("AttachmentType", ["FixtureType"])
        .structure(
            TestStruct::new(ATTACH_DEF).field("Type", TestType::Enum("AttachmentType".to_owned())),
        )
        .structure(TestStruct::new(LOCALE).field("Name", TestType::Locale))
        .structure(
            TestStruct::new(DERIVED)
                .parent(ATTACH_DEF)
                .field("Localization", class(LOCALE)),
        )
        .structure(TestStruct::new(UNRELATED).field("Type", TestType::String))
        .structure(
            TestStruct::new(PURCHASE)
                .parent(COMPONENT)
                .field("displayName", TestType::Locale)
                .field("displayType", TestType::Locale),
        )
        .record(item(HIGH, "Direct", vec![direct()]))
        .record(item(
            LOW,
            "Derived",
            vec![attached(
                TestInstance::new(DERIVED)
                    .value("Type", TestValue::text("FixtureType"))
                    .value(
                        "Localization",
                        TestValue::Struct(
                            TestInstance::new(LOCALE).value("Name", locale(SHARED_TEXT)),
                        ),
                    ),
            )],
        ))
        .record(item(HIGH, "FirstEmpty", vec![empty, direct(), purchase()]))
        .record(item(
            LOW,
            "Foreign",
            vec![attached(
                TestInstance::new(UNRELATED).value("Type", TestValue::text("ForeignType")),
            )],
        ))
}

fn attachment_schema(definition: TestType) -> DataForgeBuilder {
    DataForgeBuilder::new()
        .version(8)
        .structure(
            TestStruct::new(OWNER)
                .array("Components", TestType::StrongPointer(COMPONENT.to_owned())),
        )
        .structure(TestStruct::new(COMPONENT))
        .structure(
            TestStruct::new(ATTACHMENT)
                .parent(COMPONENT)
                .field("AttachDef", definition),
        )
}

fn schema(manufacturer_type: TestType) -> DataForgeBuilder {
    component_schema()
        .structure(
            TestStruct::new(ATTACH_DEF)
                .field("Type", TestType::String)
                .field("SubType", TestType::String)
                .field("Size", TestType::UInt16)
                .field("Grade", TestType::Int32)
                .field("Tags", TestType::String)
                .field("RequiredTags", TestType::String)
                .field("Manufacturer", manufacturer_type)
                .field("Localization", class(LOCALE)),
        )
        .structure(
            TestStruct::new(LOCALE)
                .field("Name", TestType::Locale)
                .field("ShortName", TestType::Locale)
                .field("Description", TestType::Locale),
        )
        .structure(
            TestStruct::new(PHYSICS)
                .parent(COMPONENT)
                .field("PhysType", class(RIGID)),
        )
        .structure(TestStruct::new(RIGID).field("Mass", TestType::Single))
        .structure(
            TestStruct::new(PURCHASE)
                .parent(COMPONENT)
                .field("displayName", TestType::Locale)
                .field("displayType", TestType::Locale),
        )
        .structure(TestStruct::new(MAKER).field("Code", TestType::String))
}

fn item(guid: u128, name: &str, components: Vec<TestValue>) -> TestRecord {
    TestRecord::new(
        guid,
        OWNER,
        format!("{OWNER}.{name}"),
        format!("libs/foundry/records/entities/scitem/fixture/{name}.xml"),
    )
    .value("Components", TestValue::Array(components))
}

fn manufacturer(name: &str, code: &str) -> TestRecord {
    TestRecord::new(
        MAKER_GUID,
        MAKER,
        format!("{MAKER}.{name}"),
        format!("libs/foundry/records/scitemmanufacturer/fixture/{name}.xml"),
    )
    .value("Code", TestValue::text(code))
}

fn attachment(grade: i32, manufacturer: TestValue, short_name: TestValue) -> TestValue {
    let localization = TestInstance::new(LOCALE)
        .value("Name", locale(SHARED_TEXT))
        .value("ShortName", short_name)
        .value("Description", locale(SHARED_TEXT));
    let definition = TestInstance::new(ATTACH_DEF)
        .value("Type", TestValue::text("WeaponPersonal"))
        .value("SubType", TestValue::text("Rifle"))
        .value("Size", TestValue::UInt16(3))
        .value("Grade", TestValue::Int32(grade))
        .value("Tags", TestValue::text("fixture fit tags"))
        .value("RequiredTags", TestValue::text("fixture required tags"))
        .value("Manufacturer", manufacturer)
        .value("Localization", TestValue::Struct(localization));
    attached(definition)
}

fn physics() -> TestValue {
    TestValue::Struct(TestInstance::new(PHYSICS).value(
        "PhysType",
        TestValue::Struct(TestInstance::new(RIGID).value("Mass", TestValue::Single(-0.0))),
    ))
}

fn purchase() -> TestValue {
    TestValue::Struct(
        TestInstance::new(PURCHASE)
            .value("displayName", locale(DISPLAY_NAME))
            .value("displayType", locale(DISPLAY_TYPE)),
    )
}

fn class(target: &str) -> TestType {
    TestType::Class(target.to_owned())
}

fn locale(key: &str) -> TestValue {
    TestValue::text(format!("@{key}"))
}
