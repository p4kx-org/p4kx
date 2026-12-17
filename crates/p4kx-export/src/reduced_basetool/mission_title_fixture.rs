// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::{Archive, Language};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, GlobalIniBuilder, TestEntry, TestInstance, TestRecord,
    TestStruct, TestType, TestValue, test_key,
};

use super::TestResult;
use crate::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};

const GENERATOR: &str = "ContractGenerator";
const HANDLER: &str = "ContractGeneratorHandler_List";
const CONTRACT: &str = "CareerContract";
const CHILD: &str = "SubContract";
const REQUIREMENT: &str = "ContractPrerequisite_Reputation";
const PARAMS: &str = "ContractParamOverrides";
const STRING_PARAM: &str = "ContractStringParam";
const BOOL_PARAM: &str = "ContractBoolParam";
const AUTHORED_FLAGS: &[(&str, bool)] = &[("CanBeShared", true), ("Illegal", false)];
const MISSING_TEMPLATE: u128 = 0x1111_1111_1111_1111_1111_1111_1111_1111;
const MISSING_BROKER: u128 = 0x2222_2222_2222_2222_2222_2222_2222_2222;

pub(super) fn session(archive: &Archive) -> TestResult<CatalogQuerySession<'_>> {
    Ok(CatalogQuerySession::open(
        archive,
        CatalogLanguageSelection::Selected(&[Language::English, Language::German]),
        None,
    )?)
}

pub(super) fn archive(root: &Path) -> TestResult<Archive> {
    archive_with_contract(root, contract(21, true, AUTHORED_FLAGS))
}

pub(super) fn archive_with_dangling_title(
    root: &Path,
    unreadable_broker: bool,
) -> TestResult<Archive> {
    let mut row = dangling_contract(false, AUTHORED_FLAGS);
    if unreadable_broker {
        row = row.value("missionBrokerEntry", TestValue::Reference(MISSING_BROKER));
    }
    archive_with_contract(root, row)
}

pub(super) fn archive_with_missing_template_defaults(root: &Path) -> TestResult<Archive> {
    archive_with_contract(root, dangling_contract(false, &[]))
}

pub(super) fn archive_with_title_and_missing_template(
    root: &Path,
    flags: &[(&str, bool)],
) -> TestResult<Archive> {
    archive_with_contract(root, dangling_contract(true, flags))
}

fn dangling_contract(include_title: bool, flags: &[(&str, bool)]) -> TestInstance {
    contract(21, include_title, flags).value("template", TestValue::Reference(MISSING_TEMPLATE))
}

fn archive_with_contract(root: &Path, second: TestInstance) -> TestResult<Archive> {
    let path = root.join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database(second)).encrypted())
        .entry(TestEntry::stored(
            Language::English.global_ini_path(),
            GlobalIniBuilder::new()
                .text("fixture_title", "Parent title")
                .text("fixture_description", "Parent description")
                .text("fixture_unused", "Unused")
                .build(),
        ))
        .entry(TestEntry::stored(
            Language::German.global_ini_path(),
            GlobalIniBuilder::new()
                .text("fixture_title", "Auftrag")
                .text("fixture_unused", "Unbenutzt")
                .build(),
        ))
        .write_to(&path)?;
    Ok(Archive::open_with_key(path, Some(test_key()))?)
}

fn database(second: TestInstance) -> Vec<u8> {
    DataForgeBuilder::new()
        .version(8)
        .structure(
            TestStruct::new(GENERATOR)
                .array("generators", TestType::StrongPointer(HANDLER.to_owned())),
        )
        .structure(
            TestStruct::new(HANDLER)
                .field("notForRelease", TestType::Bool)
                .field("workInProgress", TestType::Bool)
                .array("contracts", class(CONTRACT)),
        )
        .structure(
            TestStruct::new(CONTRACT)
                .field("id", TestType::Guid)
                .field("debugName", TestType::String)
                .field("paramOverrides", class(PARAMS))
                .field("template", TestType::Reference)
                .field("missionBrokerEntry", TestType::Reference)
                .array("subContracts", class(CHILD)),
        )
        .structure(
            TestStruct::new(CHILD)
                .field("id", TestType::Guid)
                .field("debugName", TestType::String)
                .array("additionalPrerequisites", class(REQUIREMENT)),
        )
        .structure(TestStruct::new(REQUIREMENT).field("exclude", TestType::Bool))
        .structure(
            TestStruct::new(PARAMS)
                .array("stringParamOverrides", class(STRING_PARAM))
                .array("boolParamOverrides", class(BOOL_PARAM)),
        )
        .structure(
            TestStruct::new(BOOL_PARAM)
                .field("param", TestType::String)
                .field("value", TestType::Bool),
        )
        .structure(
            TestStruct::new(STRING_PARAM)
                .field("param", TestType::String)
                .field("value", TestType::Locale),
        )
        .record(generator(
            10,
            "A",
            contract(20, true, AUTHORED_FLAGS).value(
                "subContracts",
                TestValue::Array(vec![TestValue::Struct(child())]),
            ),
        ))
        .record(generator(11, "B", second))
        .build()
}

fn child() -> TestInstance {
    let rule = TestInstance::new(REQUIREMENT).value("exclude", TestValue::Bool(true));
    TestInstance::new(CHILD)
        .value("id", TestValue::Guid(30))
        .value("debugName", TestValue::text("Child"))
        .value(
            "additionalPrerequisites",
            TestValue::Array(vec![TestValue::Struct(rule)]),
        )
}

fn class(name: &str) -> TestType {
    TestType::Class(name.to_owned())
}

fn generator(id: u128, name: &str, contract: TestInstance) -> TestRecord {
    let handler = TestInstance::new(HANDLER)
        .value("notForRelease", TestValue::Bool(true))
        .value("workInProgress", TestValue::Bool(false))
        .value(
            "contracts",
            TestValue::Array(vec![TestValue::Struct(contract)]),
        );
    TestRecord::new(
        id,
        GENERATOR,
        format!("ContractGenerator.{name}"),
        format!("libs/foundry/records/contracts/contractgenerator/{name}.xml"),
    )
    .value(
        "generators",
        TestValue::Array(vec![TestValue::Struct(handler)]),
    )
}

fn contract(id: u128, include_title: bool, flags: &[(&str, bool)]) -> TestInstance {
    let parameters = include_title
        .then_some(("Title", "@fixture_title"))
        .into_iter()
        .chain([("Description", "@fixture_description")])
        .map(|(name, key)| {
            TestValue::Struct(
                TestInstance::new(STRING_PARAM)
                    .value("param", TestValue::text(name))
                    .value("value", TestValue::text(key)),
            )
        })
        .collect();
    let flags = flags
        .iter()
        .copied()
        .map(|(name, value)| {
            TestValue::Struct(
                TestInstance::new(BOOL_PARAM)
                    .value("param", TestValue::text(name))
                    .value("value", TestValue::Bool(value)),
            )
        })
        .collect();
    TestInstance::new(CONTRACT)
        .value("id", TestValue::Guid(id))
        .value("debugName", TestValue::text("Parent"))
        .value(
            "paramOverrides",
            TestValue::Struct(
                TestInstance::new(PARAMS)
                    .value("stringParamOverrides", TestValue::Array(parameters))
                    .value("boolParamOverrides", TestValue::Array(flags)),
            ),
        )
}
