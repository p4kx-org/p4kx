// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{DataForgeBuilder, TestStruct, TestType};

pub(super) fn class(name: &str) -> TestType {
    TestType::Class(name.to_owned())
}

pub(super) fn component(name: &str) -> TestStruct {
    TestStruct::new(name).parent("DataForgeComponentParams")
}

pub(super) fn builder() -> DataForgeBuilder {
    with_definition(item_definition())
}

pub(super) fn item_definition() -> TestStruct {
    TestStruct::new("SItemDefinition")
        .field("Type", TestType::Enum("EItemType".to_owned()))
        .field("Tags", TestType::String)
        .field("RequiredTags", TestType::String)
        .field("Localization", class("SCItemLocalization"))
}

pub(super) fn with_definition(definition: TestStruct) -> DataForgeBuilder {
    [
        TestStruct::new("SCItemLocalization")
            .field("Name", TestType::Locale)
            .field("Description", TestType::Locale),
        TestStruct::new("EntityClassDefinition").array(
            "Components",
            TestType::StrongPointer("DataForgeComponentParams".to_owned()),
        ),
        TestStruct::new("DataForgeComponentParams"),
        component("SAttachableComponentParams").field("AttachDef", class("SItemDefinition")),
        definition,
        component("VehicleComponentParams")
            .field("vehicleDefinition", TestType::String)
            .field("modification", TestType::String)
            .field("vehicleName", TestType::Locale),
        component("SItemPortContainerComponentParams").array("Ports", class("SItemPortDef")),
        TestStruct::new("SItemPortDef")
            .field("Name", TestType::String)
            .field("PortTags", TestType::String)
            .field("RequiredPortTags", TestType::String)
            .array("Types", class("SItemPortDefTypes")),
        TestStruct::new("SItemPortDefTypes").field("Type", TestType::String),
        TestStruct::new("Tag")
            .field("tagName", TestType::String)
            .field("legacyGUID", TestType::UInt32)
            .array("children", TestType::ReferenceTo("Tag".into())),
        TestStruct::new("TagDatabase").array("tags", TestType::ReferenceTo("Tag".into())),
    ]
    .into_iter()
    .fold(
        DataForgeBuilder::new()
            .version(8)
            .enumeration("EItemType", ["PowerPlant", "Paints"]),
        DataForgeBuilder::structure,
    )
}
