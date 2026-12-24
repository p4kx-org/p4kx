// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::Archive;
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestContainer, TestEntry, TestInstance, TestRecord,
    TestStruct, TestType, TestValue,
};

use super::fixture::{PLANET, dataforge, provider_record};

pub(super) fn malformed_provider(
    path: &Path,
    field: &str,
) -> Result<Archive, Box<dyn std::error::Error>> {
    const ENTITY: u128 = 0x1000_0000_0000_4000_8000_0000_0000_0007;
    let params = TestInstance::new("MineableParams").value(field, TestValue::Bool(true));
    let entity = TestRecord::new(
        ENTITY,
        "EntityClassDefinition",
        "EntityClassDefinition.Rock",
        "libs/foundry/records/entities/mineable/rock.xml",
    )
    .value(
        "Components",
        TestValue::Array(vec![TestValue::Struct(params)]),
    );
    let element = TestInstance::new("HarvestableElement")
        .value("harvestableEntityClass", TestValue::Reference(ENTITY));
    let group = TestInstance::new("HarvestableElementGroup").value(
        "harvestables",
        TestValue::Array(vec![TestValue::Struct(element)]),
    );
    let preset = provider_record().value(
        "harvestableGroups",
        TestValue::Array(vec![TestValue::Struct(group)]),
    );
    let bytes = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("DataForgeComponentParams"))
        .structure(TestStruct::new("EntityClassDefinition").array(
            "Components",
            TestType::StrongPointer("DataForgeComponentParams".to_owned()),
        ))
        .structure(
            TestStruct::new("MineableParams")
                .parent("DataForgeComponentParams")
                .field(field, TestType::Bool),
        )
        .structure(
            TestStruct::new("HarvestableElement")
                .field("harvestableEntityClass", TestType::Reference),
        )
        .structure(TestStruct::new("HarvestableElementGroup").array(
            "harvestables",
            TestType::Class("HarvestableElement".to_owned()),
        ))
        .structure(TestStruct::new("HarvestableProviderPreset").array(
            "harvestableGroups",
            TestType::Class("HarvestableElementGroup".to_owned()),
        ))
        .record(entity)
        .record(preset)
        .build();
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", bytes))
        .write_to(path)?;
    Ok(Archive::open(path)?)
}

pub(super) fn two_systems(path: &Path) -> Result<Archive, Box<dyn std::error::Error>> {
    let root = |system: &str| {
        let xml = format!(
            r#"<ObjectContainer><ChildObjectContainers>
            <Child starMapRecord="{PLANET}" entityName="{system}" pos="10,0,0"/>
            </ChildObjectContainers></ObjectContainer>"#,
        );
        let descriptor = TestContainer::new()
            .entry(TestEntry::stored(format!("{system}system.xml"), xml))
            .build();
        TestEntry::stored(
            format!("Data/ObjectContainers/PU/system/{system}/{system}system.socpak"),
            descriptor,
        )
    };
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", dataforge()))
        .entry(root("z"))
        .entry(root("a"))
        .write_to(path)?;
    Ok(Archive::open(path)?)
}
