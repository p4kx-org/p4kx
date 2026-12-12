// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};

const MODE: &str = "GameMode";
const MODE_ID: &str = "EGameModeId";
const SPAWN_BASE: &str = "SISpawningModule";
const SPAWN: &str = "SEASpawning";
const PLAYER: &str = "SEAPlayerSpawnProperties";
const SETUP: &str = "SEALoadoutSetup";
const CUSTOM_POLICY: &str = "EACustomLoadoutInPresetSelection";
const LAYER: &str = "SEAGlobalSpecialLoadout";
const PRESET: &str = "SEALoadoutSet";
const TEAM: &str = "SEALoadoutCollection";
const SLOT: &str = "SEALoadoutItem";
const ATTACHMENT: &str = "SEALoadoutAttachment";
const EXPLICIT: &str = "SEALoadoutExplicit";
const ITEM: &str = "EntityClassDefinition";
const ITEM_SLOT: &str = "FixtureItemSlot";
const ATTACHMENT_SLOT: &str = "FixtureAttachmentSlot";
const LAYER_GUID: u128 = 2;
const ITEM_GUID: u128 = 3;

#[derive(Clone, Copy)]
pub(super) enum Layout {
    Historical,
    FlatCustomLoadout,
    InlineCustomLoadout,
}

pub(super) fn database(layout: Layout) -> DataForgeBuilder {
    let builder = DataForgeBuilder::new()
        .version(8)
        .enumeration(MODE_ID, ["FixtureFlight"])
        .enumeration(CUSTOM_POLICY, ["Excluded", "Included", "IncludedAsDefault"])
        .enumeration(ITEM_SLOT, ["FixtureHelmet", "FixtureUndersuit"])
        .enumeration(ATTACHMENT_SLOT, ["FixtureAttachment"]);
    define_mode(builder, layout)
        .structure(
            TestStruct::new(LAYER)
                .array("sharedLoadouts", class(PRESET))
                .array("teamLoadouts", class(TEAM)),
        )
        .structure(TestStruct::new(TEAM).array("availableLoadouts", class(PRESET)))
        .structure(
            TestStruct::new(PRESET)
                .field("displayName", TestType::Locale)
                .field("icon", TestType::String)
                .array("itemSlots", class(SLOT)),
        )
        .structure(
            TestStruct::new(SLOT)
                .field("itemSlot", TestType::Enum(ITEM_SLOT.to_owned()))
                .field("itemClass", item_reference())
                .array("itemAttachements", class(ATTACHMENT))
                .array("itemExplicit", class(EXPLICIT)),
        )
        .structure(
            TestStruct::new(ATTACHMENT)
                .field("attachmentSlot", TestType::Enum(ATTACHMENT_SLOT.to_owned()))
                .field("attachementClass", item_reference()),
        )
        .structure(
            TestStruct::new(EXPLICIT)
                .field("itemPort", TestType::String)
                .field("itemClass", item_reference()),
        )
        .structure(TestStruct::new(ITEM))
        .record(mode(layout))
        .record(layer())
        .record(TestRecord::new(
            ITEM_GUID,
            ITEM,
            "EntityClassDefinition.FixtureHelmet",
            "fixtures/helmet.xml",
        ))
}

fn define_mode(builder: DataForgeBuilder, layout: Layout) -> DataForgeBuilder {
    builder
        .structure(
            TestStruct::new(MODE)
                .field("id", TestType::Enum(MODE_ID.to_owned()))
                .field("locDisplayName", TestType::Locale)
                .field("spawning", TestType::StrongPointer(SPAWN_BASE.to_owned())),
        )
        .structure(TestStruct::new(SPAWN_BASE))
        .structure(
            TestStruct::new(SPAWN)
                .parent(SPAWN_BASE)
                .field("playerSpawnProperties", class(PLAYER)),
        )
        .structure(
            TestStruct::new(PLAYER)
                .field("loadoutSetup", TestType::StrongPointer(SETUP.to_owned())),
        )
        .structure(setup_schema(layout))
}

fn setup_schema(layout: Layout) -> TestStruct {
    let setup = TestStruct::new(SETUP)
        .field("loadCustomizationSnapshot", TestType::Bool)
        .field("forcedLoadout", TestType::ReferenceTo(LAYER.to_owned()));
    match layout {
        Layout::Historical => setup,
        Layout::FlatCustomLoadout => setup
            .field(
                "customLoadoutInPresetSelection",
                TestType::Enum(CUSTOM_POLICY.to_owned()),
            )
            .field("customLoadoutDisplayName", TestType::Locale)
            .field("customLoadoutIcon", TestType::String),
        Layout::InlineCustomLoadout => setup
            .field(
                "customLoadoutInPresetSelection",
                TestType::Enum(CUSTOM_POLICY.to_owned()),
            )
            .field("customLoadout", class(PRESET)),
    }
}

fn mode(layout: Layout) -> TestRecord {
    let setup = TestInstance::new(SETUP)
        .value("loadCustomizationSnapshot", TestValue::Bool(true))
        .value("forcedLoadout", TestValue::Reference(LAYER_GUID));
    let setup = match layout {
        Layout::Historical => setup,
        Layout::FlatCustomLoadout => setup
            .value(
                "customLoadoutInPresetSelection",
                TestValue::text("Included"),
            )
            .value("customLoadoutDisplayName", TestValue::text("@shared"))
            .value("customLoadoutIcon", TestValue::text("ui/fixture.tif")),
        Layout::InlineCustomLoadout => setup
            .value(
                "customLoadoutInPresetSelection",
                TestValue::text("IncludedAsDefault"),
            )
            .value(
                "customLoadout",
                TestValue::Struct(preset("@shared", "ui/custom.tif")),
            ),
    };
    let player = TestInstance::new(PLAYER).value("loadoutSetup", TestValue::Struct(setup));
    let spawn = TestInstance::new(SPAWN).value("playerSpawnProperties", TestValue::Struct(player));
    TestRecord::new(1, MODE, "GameMode.FixtureFlight", "fixtures/flight.xml")
        .value("id", TestValue::text("FixtureFlight"))
        .value("locDisplayName", TestValue::text("@own_type"))
        .value("spawning", TestValue::Struct(spawn))
}

fn preset(display_name: &str, icon: &str) -> TestInstance {
    let attachment = TestInstance::new(ATTACHMENT)
        .value("attachmentSlot", TestValue::text("FixtureAttachment"))
        .value("attachementClass", TestValue::Reference(ITEM_GUID));
    let explicit = TestInstance::new(EXPLICIT)
        .value("itemPort", TestValue::text("helmet"))
        .value("itemClass", TestValue::Reference(ITEM_GUID));
    let first = TestInstance::new(SLOT)
        .value("itemSlot", TestValue::text("FixtureHelmet"))
        .value("itemClass", TestValue::Reference(ITEM_GUID))
        .value(
            "itemAttachements",
            TestValue::Array(vec![TestValue::Struct(attachment)]),
        )
        .value(
            "itemExplicit",
            TestValue::Array(vec![TestValue::Struct(explicit)]),
        );
    let second = TestInstance::new(SLOT)
        .value("itemSlot", TestValue::text("FixtureUndersuit"))
        .value("itemClass", TestValue::Null);
    TestInstance::new(PRESET)
        .value("displayName", TestValue::text(display_name))
        .value("icon", TestValue::text(icon))
        .value(
            "itemSlots",
            TestValue::Array(vec![TestValue::Struct(first), TestValue::Struct(second)]),
        )
}

fn layer() -> TestRecord {
    TestRecord::new(LAYER_GUID, LAYER, "FixtureLayer", "fixtures/layer.xml")
        .value(
            "sharedLoadouts",
            TestValue::Array(vec![TestValue::Struct(preset(
                "@resource_name",
                "ui/pilot.tif",
            ))]),
        )
        .value("teamLoadouts", TestValue::Array(Vec::new()))
}

fn class(name: &str) -> TestType {
    TestType::Class(name.to_owned())
}

fn item_reference() -> TestType {
    TestType::ReferenceTo(ITEM.to_owned())
}
