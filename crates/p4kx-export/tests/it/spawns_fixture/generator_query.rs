// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::time::UNIX_EPOCH;

use p4kx_export::CatalogOptions;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
    ContractGeneratorDefinition, ContractSnapshot, SourcePayload, SourceValueRef,
};
use p4kx_extraction::{Archive, DataForgeEntry, InputScope, SourceLocation};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestValue,
};
use serde::Serialize;
use serde_json::Value;

use super::{
    CONTRACT, GENERATOR, array, location, npc, overrides, property, ships, structures, tag_records,
    text,
};

use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

pub(crate) const SHIPS: &str = "/contractShipSpawns";
pub(crate) const ENTITIES: &str = "/contractEntitySpawns";
pub(crate) const LOCATIONS: &str = "/contractLocationQueries";
pub(crate) const NPCS: &str = "/contractNpcSpawns";

const NPC_WEIGHT: f32 = 0.625;

fn npc_with_weight() -> TestValue {
    let option = TestInstance::new("SpawnDescription_NPCOption")
        .value("weight", TestValue::Single(NPC_WEIGHT));
    let group = TestInstance::new("SpawnDescription_NPC_Group")
        .value("Name", text("Fixture Guard Group"))
        .value("options", array(vec![TestValue::Struct(option)]));
    property(
        "Guard",
        "",
        TestInstance::new("MissionPropertyValue_NPCSpawnDescriptions")
            .value("spawnDescriptions", array(vec![TestValue::Struct(group)])),
    )
}

pub(crate) fn generator() -> TestRecord {
    let properties = vec![
        ships("WaveA", "", Some(3)),
        ships("WaveB", "", Some(1)),
        ships("WaveAlias", "", Some(3)),
        npc::entities("FirstCrate", "", Some("First")),
        npc::entities("SecondCrate", "", Some("Second")),
        location("SinglePlace", "", None),
        location("SeveralPlaces", "", Some((1, 3))),
        npc_with_weight(),
    ];
    let contract = TestInstance::new("CareerContract")
        .value("id", TestValue::Guid(CONTRACT))
        .value("debugName", text("SpawnScope"))
        .value("paramOverrides", overrides(properties));
    let handler = TestInstance::new("ContractGeneratorHandler_Career")
        .value("debugName", text("SpawnHandler"))
        .value("contracts", array(vec![TestValue::Struct(contract)]));
    TestRecord::new(
        GENERATOR,
        "ContractGenerator",
        "ContractGenerator.SpawnScope",
        "libs/foundry/records/contracts/contractgenerator/spawn_scope.xml",
    )
    .value("generators", array(vec![TestValue::Struct(handler)]))
}

fn open_archive(forge: Vec<u8>) -> TestResult<(tempfile::TempDir, Archive)> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    ArchiveBuilder::v2()
        .entry(TestEntry::zstd("Data/Game2.dcb", forge).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    Ok((folder, archive))
}

pub(crate) fn with_catalog_parity<T>(
    inspect: impl FnOnce(&Value, ContractSnapshot<'_>) -> TestResult<T>,
) -> TestResult<T> {
    let records = tag_records();
    let record_index = u32::try_from(records.len())?;
    let forge = records
        .into_iter()
        .chain([generator()])
        .fold(
            structures::structures(DataForgeBuilder::new().version(8)),
            DataForgeBuilder::record,
        )
        .build();
    let (_folder, archive) = open_archive(forge)?;
    let input = DataForgeEntry::read(&archive)?;
    let catalogs = FixtureCatalogs::build(&archive, &input, CatalogOptions::new(UNIX_EPOCH))?;
    CatalogQuerySession::from_entry(
        &archive,
        &input,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?
    .with_contracts(
        CatalogRecordSelection::RecordIndex(record_index),
        None,
        |snapshot| {
            owner_evidence(&catalogs, &snapshot, record_index)?;
            check_expected_rows(&catalogs.markers, &snapshot)?;
            inspect(&catalogs.markers, snapshot)
        },
    )?
}

fn owner_evidence(
    catalogs: &FixtureCatalogs,
    snapshot: &ContractSnapshot<'_>,
    record_index: u32,
) -> TestResult {
    let [owner] = snapshot.generators.as_slice() else {
        return Err("one physical Generator selected by the SDK".into());
    };
    assert_eq!(
        owner.header().record_index().value().copied(),
        Some(record_index),
        "the typed query selected the fixture's actual physical Generator"
    );
    assert!(
        snapshot.dependency_generators.is_empty()
            && snapshot.coverage.dependencies.forward_records.is_empty()
            && snapshot.coverage.projection_failures.is_empty(),
        "only the intended physical owner supplies spawn projections"
    );
    assert_eq!(
        Some(&wire_value(owner.source())?),
        catalogs
            .markers
            .pointer("/definitions/contractGenerators/rows/0/source"),
        "the raw Generator arena, authored order and per-field origins match the producer"
    );
    assert_marker_inventory(&snapshot.source_inventory);
    catalogs.assert_row_sources("/definitions/contractGenerators/rows/0/source")?;
    catalogs.assert_payload("/definitions/contractGenerators/rows/0/source/values/0/value")?;
    for (kind, field) in [
        ("SpawnDescription_Ship", "weight"),
        ("SpawnDescription_Entity", "amount"),
        ("MissionPropertyValue_Locations", "maxLocationsToFind"),
        ("SpawnDescription_NPCOption", "weight"),
    ] {
        verify_operand(catalogs, owner, record_index, kind, field)?;
    }
    Ok(())
}

fn verify_operand(
    catalogs: &FixtureCatalogs,
    owner: &ContractGeneratorDefinition<'_>,
    record_index: u32,
    kind: &str,
    field: &str,
) -> TestResult {
    let reference = original_operand(owner, kind, field).ok_or("actual numeric spawn operand")?;
    let operand = owner
        .source()
        .value(reference)
        .ok_or("linked original spawn operand")?;
    assert!(
        matches!(operand.value().value(), Some(SourcePayload::Number { .. })),
        "the original {kind}.{field} retains a typed number"
    );
    let origin = operand.value().origin();
    assert_eq!(
        origin.contains_encrypted_source(),
        Some(true),
        "the exact original {kind}.{field} came from the encrypted Entry"
    );
    assert!(
        origin.source_set_complete(),
        "the exact original {kind}.{field} has complete field evidence"
    );
    assert!(
        origin.source_uses_refs().is_empty(),
        "public numeric operand has no source IDs"
    );
    let index = reference.value_index();
    let path = format!("/definitions/contractGenerators/rows/0/source/values/{index}/value");
    let uses = catalogs.contributors(&path)?;
    assert!(uses.iter().any(|used| {
        used.scope() == InputScope::Payload
            && matches!(used.location(), SourceLocation::Subresource { namespace, indices, field }
                if namespace == "dataforgeValue" && indices.as_slice() == [u64::from(record_index), index] && field == "$value")
    }), "the Full producer resolves the exact record and value occurrence for {kind}.{field}");
    Ok(())
}

fn original_operand(
    owner: &ContractGeneratorDefinition<'_>,
    kind: &str,
    field: &str,
) -> Option<SourceValueRef> {
    owner.source().values().iter().find_map(|node| {
        let SourcePayload::Struct {
            source_type,
            fields,
            ..
        } = node.value().value()?
        else {
            return None;
        };
        if source_type.value().copied() != Some(kind) {
            return None;
        }
        let field = fields
            .iter()
            .find(|candidate| candidate.name().value().copied() == Some(field))?;
        Some(field.value())
    })
}

fn check_expected_rows(catalog: &Value, snapshot: &ContractSnapshot<'_>) -> TestResult {
    assert_eq!(
        snapshot
            .npc_spawns
            .first()
            .and_then(|pool| pool.groups.first())
            .and_then(|group| group.options.first())
            .and_then(|option| option.weight),
        Some(NPC_WEIGHT),
        "the selected NPC spawn preserves the original numeric option weight"
    );
    for (dataset, expected_rows, actual) in [
        (SHIPS, 2, wire_value(&snapshot.ship_spawns)?),
        (ENTITIES, 2, wire_value(&snapshot.entity_spawns)?),
        (LOCATIONS, 2, wire_value(&snapshot.location_queries)?),
        (NPCS, 1, wire_value(&snapshot.npc_spawns)?),
    ] {
        assert_eq!(
            actual.as_array().map(Vec::len),
            Some(expected_rows),
            "the selected owner contributes the expected number of distinct {dataset} rows"
        );
        assert_eq!(
            Some(&actual),
            catalog.pointer(dataset),
            "{dataset} retains canonical content, deduplication and GUID order"
        );
    }
    Ok(())
}

fn wire_value(value: &impl Serialize) -> serde_json::Result<Value> {
    serde_json::from_slice(&serde_json::to_vec(value)?)
}

#[test]
fn physical_generator_reaches_the_normal_spawn_projections() -> TestResult {
    with_catalog_parity(|_, _| Ok(()))
}

fn ship_template() -> DataForgeBuilder {
    let contract = TestInstance::new("CareerContract")
        .value("id", TestValue::Guid(CONTRACT))
        .value("template", super::reference(super::TEMPLATE));
    let handler = TestInstance::new("ContractGeneratorHandler_Career")
        .value("contracts", array(vec![TestValue::Struct(contract)]));
    let owner = TestRecord::new(
        GENERATOR,
        "ContractGenerator",
        "ContractGenerator.Ships",
        "libs/foundry/records/contracts/contractgenerator/ships.xml",
    )
    .value("generators", array(vec![TestValue::Struct(handler)]));
    let template = TestRecord::new(
        super::TEMPLATE,
        "ContractTemplate",
        "ContractTemplate.Ships",
        "libs/foundry/records/contracts/contracttemplates/ships.xml",
    )
    .value(
        "contractProperties",
        array(vec![ships("Wave", "", Some(3))]),
    );
    structures::structures(DataForgeBuilder::new().version(8))
        .record(owner)
        .record(template)
}

#[test]
fn unreadable_parent_name_keeps_the_child_tag_projection_failure() -> TestResult {
    let root = TestRecord::new(super::TAG_ROOT, "Tag", "Tag.Root", super::TAG_PATH)
        .value(
            "tagName",
            TestValue::Raw((u32::MAX - 1).to_le_bytes().to_vec()),
        )
        .value("legacyGUID", TestValue::UInt32(u32::MAX))
        .value("children", array(vec![super::reference(super::TAG_SHIP)]));
    let database = TestRecord::new(
        super::DATABASE,
        "TagDatabase",
        "TagDatabase.Root",
        super::TAG_PATH,
    )
    .value("tags", array(vec![super::reference(super::TAG_ROOT)]));
    let forge = ship_template()
        .record(database)
        .record(root)
        .record(super::tag(super::TAG_SHIP, "Ship", Vec::new()));
    let (_folder, archive) = open_archive(forge.build())?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let all = CatalogRecordSelection::All;
    parsed.with_contract_summaries_and_ship_spawns(all, None, |checked| {
        let failures = &checked.summaries().coverage.projection_failures;
        assert!(
            !failures.is_empty(),
            "the parent makes the selected path unreadable"
        );
        parsed
            .values_only()
            .with_contract_summaries_and_ship_spawns(all, None, |values| {
                assert_eq!(
                    &values.summaries().selection.projection_failures,
                    failures,
                    "same failed projection"
                );
                assert_eq!(
                    values.rows().len(),
                    checked.rows().len(),
                    "same selected contracts"
                );
                assert_eq!(
                    values.ship_spawns().len(),
                    checked.ship_spawns().len(),
                    "same retained spawn pools"
                );
            })
    })??;
    Ok(())
}

#[test]
fn contract_values_keep_template_spawns_with_a_dangling_ship_tag() -> TestResult {
    let (_folder, archive) = open_archive(ship_template().build())?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let all = CatalogRecordSelection::All;
    let expected = parsed.with_contract_summaries_and_ship_spawns(all, None, |view| {
        assert!(
            view.summaries().coverage.projection_failures.is_empty(),
            "GUID fallback is usable"
        );
        assert_eq!(view.ship_spawns().len(), 1, "one ship pool");
        assert_eq!(view.rows().len(), 1, "one physical contract");
        serde_json::to_value(view.ship_spawns())
    })??;
    parsed
        .values_only()
        .with_contract_summaries_and_ship_spawns(all, None, |view| -> TestResult {
            assert!(
                view.summaries().selection.projection_failures.is_empty(),
                "same GUID fallback"
            );
            assert_eq!(view.rows().len(), 1, "one physical contract");
            assert_eq!(
                serde_json::to_value(view.ship_spawns())?,
                expected,
                "same pool"
            );
            Ok(())
        })?
}
