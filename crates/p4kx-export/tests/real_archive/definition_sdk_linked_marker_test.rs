// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::component_definitions::{
    ConsumableSubtype, ConsumableType,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, DataForge, DataForgeEntry, Language};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue, write_build_manifest,
};

use super::{
    CONSUMABLE, DefinitionEvidence, SUBTYPE as SUBTYPE_TABLE, TestResult, selection, values,
    verify_linked_tool_definitions,
};
use crate::consumable_fixture;

const GLOBAL: &str = "libs/foundry/records/fixtures/mining_global.xml";
const SUBTYPE: &str = "libs/foundry/records/fixtures/consumable_subtype.xml";
const RTPC: &str = "AudioRtpc";

#[test]
fn localized_scope_preserves_consumable_subtypes_and_discovery() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(r"Data\Game2.dcb", database()))
        .entry(TestEntry::stored(
            Language::English.global_ini_path(),
            b"broken\nfixture_subtype=Fixture subtype\n",
        ))
        .write_to(&path)?;
    let archive = Archive::open(&path)?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::English, Language::French]),
        None,
    )?;
    let read = |parsed: &ParsedCatalogQueries<'_>| {
        parsed.with_consumable_subtypes(CatalogRecordSelection::All, None, |snapshot| {
            assert_eq!(snapshot.rows().len(), 1);
            assert_eq!(snapshot.requested_languages(), session.languages());
            assert_eq!(snapshot.available_languages(), [Language::English]);
            assert_eq!(snapshot.localization_notes().len(), 1);
            format!("{snapshot:?}")
        })
    };
    let expected = read(&session.parsed(None)?)?;
    assert_eq!(session.with_localized_queries(None, read)?, expected);
    Ok(())
}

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
        [physical(&forge, GLOBAL)?],
        [physical(&forge, SUBTYPE)?],
    )
}

#[test]
fn scoped_consumable_definition_witness_checks_ordered_original_values() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    write_build_manifest(
        directory.path(),
        "fixture",
        "1.2.3",
        "458",
        "consumable-components",
    )?;
    ArchiveBuilder::new()
        .entry(TestEntry::stored(
            r"Data\Game2.dcb",
            consumable_fixture::database().build(),
        ))
        .write_to(&path)?;
    let archive = Archive::open(&path)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let build = archive.build().ok_or("the fixture Build manifest")?;
    let scope = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let parsed = scope.parsed(None)?;
    let producer = DefinitionEvidence::new(&archive, &entry, &forge, build)?;
    let group = physical(&forge, "fixture/type/group.xml")?;
    parsed.with_consumable_types(
        CatalogRecordSelection::RecordIndex(group),
        None,
        |snapshot| {
            producer.verify(
                &snapshot,
                group,
                &CONSUMABLE,
                ConsumableType::source,
                values::consumable_type,
            )
        },
    )??;
    let subtype = physical(&forge, "fixture/subtype/mixed.xml")?;
    parsed.with_consumable_subtypes(
        CatalogRecordSelection::RecordIndex(subtype),
        None,
        |snapshot| {
            producer.verify(
                &snapshot,
                subtype,
                &SUBTYPE_TABLE,
                ConsumableSubtype::source,
                values::consumable_subtype,
            )
        },
    )??;
    Ok(())
}

fn physical(forge: &DataForge<'_>, path: &str) -> TestResult<u32> {
    Ok(forge
        .records_at_path(path)
        .next()
        .ok_or("one authored definition")?
        .index())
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
