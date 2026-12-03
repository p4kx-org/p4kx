// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use p4kx_extraction::{Archive, DataForgeEntry, Language};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue, write_build_manifest,
};

use super::{TestResult, selection, verify_linked_tool_definitions};

const GLOBAL: &str = "libs/foundry/records/fixtures/mining_global.xml";
const SUBTYPE: &str = "libs/foundry/records/fixtures/consumable_subtype.xml";
const RTPC: &str = "AudioRtpc";

#[test]
fn linked_component_definition_witness_uses_exact_marker_and_full_owners() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    write_build_manifest(
        directory.path(),
        "fixture",
        "1.2.3",
        "457",
        "linked-component",
    )?;
    ArchiveBuilder::new()
        .entry(TestEntry::stored(r"Data\Game2.dcb", database()))
        .entry(TestEntry::stored(
            Language::English.global_ini_path(),
            b"fixture_subtype=Fixture subtype\n",
        ))
        .write_to(&path)?;
    let archive = Archive::open(&path)?;
    let build = archive.build().ok_or("the fixture Build manifest")?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let physical = |path| {
        forge
            .records_at_path(path)
            .next()
            .map(|record| record.index())
            .ok_or("the fixture definition Record")
    };
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    verify_linked_tool_definitions(
        &session.parsed(None)?,
        &archive,
        &entry,
        &forge,
        build,
        [physical(GLOBAL)?],
        [physical(SUBTYPE)?],
    )
}

fn database() -> Vec<u8> {
    let global = selection::MINING_LASER_GLOBAL;
    let subtype = selection::CONSUMABLE_SUBTYPE;
    let rtpc = TestInstance::new(RTPC).value("rtpc", TestValue::text("FixtureControl"));
    DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new(RTPC).field("rtpc", TestType::String))
        .structure(
            TestStruct::new(global)
                .field("throttleChangePerAction", TestType::Single)
                .field("blockThrottleChangeWhenNotFiring", TestType::Bool)
                .field("throttleRTPC", TestType::Class(RTPC.to_owned())),
        )
        .structure(
            TestStruct::new(subtype)
                .field("typeName", TestType::String)
                .field("consumableName", TestType::Locale),
        )
        .record(
            TestRecord::new(1, global, global, GLOBAL)
                .value("throttleChangePerAction", TestValue::Single(0.5))
                .value("blockThrottleChangeWhenNotFiring", TestValue::Bool(true))
                .value("throttleRTPC", TestValue::Struct(rtpc)),
        )
        .record(
            TestRecord::new(2, subtype, subtype, SUBTYPE)
                .value("typeName", TestValue::text("FixtureSubtype"))
                .value("consumableName", TestValue::text("@fixture_subtype")),
        )
        .build()
}
