// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::CatalogOptions;
use p4kx_export::catalog_queries::location_vocabulary::{
    LocationVocabularyFamily as Family, LocationVocabularyRows, LocationVocabularySnapshot,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
};
use p4kx_extraction::{Archive, DataForgeEntry, Language, SourceLocation, SourceValueState};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestRecord, TestStruct, TestType, TestValue,
    test_key,
};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};

use super::super::LOCATION_ENTITIES;
use super::{Route, TestResult};
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

#[path = "../it/location_vocabulary_fixture.rs"]
mod fixture;

const CLASSES: &str = "/definitions/locationClasses";
const CLASS_REGISTRIES: &str = "/definitions/locationRegistries/classes";
const CLASS_REGISTRY_INDEX: u32 = 4;

const DATASETS: [(Family, &str); 7] = [
    (Family::Classes, CLASSES),
    (Family::Functions, "/definitions/locationFunctions"),
    (Family::Sizes, "/definitions/locationSizes"),
    (Family::ResourceSlots, "/definitions/locationResourceSlots"),
    (Family::ClassRegistries, CLASS_REGISTRIES),
    (
        Family::FunctionRegistries,
        "/definitions/locationRegistries/functions",
    ),
    (
        Family::SizeRegistries,
        "/definitions/locationRegistries/sizes",
    ),
];

pub(super) fn read() -> TestResult<Vec<Route>> {
    let (_directory, archive) = open(DataForgeStorage::Encrypted)?;
    let entry = DataForgeEntry::read(&archive)?;
    let catalog = FixtureCatalogs::build(&archive, &entry, CatalogOptions::new(UNIX_EPOCH))?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    DATASETS
        .into_iter()
        .map(|(family, path)| {
            parsed.with_location_vocabulary(
                family,
                CatalogRecordSelection::All,
                None,
                |snapshot| verify_family(path, &snapshot, &catalog),
            )?
        })
        .collect()
}

fn verify_family(
    path: &'static str,
    snapshot: &LocationVocabularySnapshot<'_>,
    catalog: &FixtureCatalogs,
) -> TestResult<Route> {
    assert_marker_inventory(&snapshot.source_inventory);
    match &snapshot.rows {
        LocationVocabularyRows::Classes(rows) => {
            compare(path, snapshot.availability, rows, catalog)
        }
        LocationVocabularyRows::Functions(rows) | LocationVocabularyRows::Sizes(rows) => {
            compare(path, snapshot.availability, rows, catalog)
        }
        LocationVocabularyRows::ResourceSlots(rows) => {
            let [slot] = rows.as_slice() else {
                return Err("one original resource slot".into());
            };
            let count = slot.number_of_resource_slots_per_entity();
            assert_eq!(
                count.value(),
                Some(&3),
                "resource slot count keeps its signed integer"
            );
            assert_eq!(
                count.origin().contains_encrypted_source(),
                Some(true),
                "resource slot count is encrypted at source"
            );
            let auto_consume = slot.auto_consume_if_player_at_location();
            assert_eq!(auto_consume.value(), Some(&false), "authored false");
            assert_eq!(
                auto_consume.origin().contains_encrypted_source(),
                Some(true),
                "resource slot consumption flag is encrypted at source"
            );
            compare(path, snapshot.availability, rows, catalog)
        }
        LocationVocabularyRows::ClassRegistries(rows)
        | LocationVocabularyRows::FunctionRegistries(rows)
        | LocationVocabularyRows::SizeRegistries(rows) => {
            compare(path, snapshot.availability, rows, catalog)
        }
        _ => Err("unrecognized typed vocabulary family".into()),
    }
}

fn compare<Row: JsonSchema + Serialize>(
    path: &'static str,
    availability: DatasetAvailability,
    rows: &[Row],
    catalog: &FixtureCatalogs,
) -> TestResult<Route> {
    let query = json!({"availability": availability, "rows": rows});
    assert_eq!(
        catalog.markers.pointer(path),
        Some(&query),
        "selected {path} rows use the canonical schema and markers"
    );
    for index in 0..rows.len() {
        catalog.assert_row_sources(&format!("{path}/rows/{index}"))?;
    }
    Route::queried_rows(path, rows, None)
}

#[test]
fn vocabulary_sdk_keeps_original_registry_slots_without_opening_unselected_bodies() -> TestResult<()>
{
    let (_directory, archive) = open(DataForgeStorage::Plain)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let class = forge.record(1).ok_or("original class Record")?;
    let proof_archive = Archive::open_with_key(archive.path(), Some(test_key()))?;
    let proof_entry = DataForgeEntry::read(&proof_archive)?;
    let catalog = FixtureCatalogs::build(
        &proof_archive,
        &proof_entry,
        CatalogOptions::new(UNIX_EPOCH),
    )?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    for (selection, expected) in [
        (CatalogRecordSelection::Guid(class.guid()), Some(1)),
        (CatalogRecordSelection::RecordIndex(0), Some(0)),
        (CatalogRecordSelection::RecordIndex(2), None),
    ] {
        parsed.with_location_vocabulary(Family::Classes, selection, None, |snapshot| {
            verify_class(&snapshot, expected, &catalog)
        })??;
    }
    parsed.with_location_vocabulary(
        Family::ClassRegistries,
        CatalogRecordSelection::RecordIndex(CLASS_REGISTRY_INDEX),
        None,
        |snapshot| verify_registry(&snapshot, &catalog),
    )??;
    assert_eq!(
        archive.key_demand().snapshot().unread(),
        0,
        "vocabulary never attempts the inaccessible locale"
    );
    Ok(())
}

fn verify_class(
    snapshot: &LocationVocabularySnapshot<'_>,
    expected: Option<u32>,
    catalog: &FixtureCatalogs,
) -> TestResult<()> {
    assert_marker_inventory(&snapshot.source_inventory);
    let LocationVocabularyRows::Classes(rows) = &snapshot.rows else {
        return Err("typed class selection".into());
    };
    let positions = rows
        .iter()
        .map(|row| {
            row.source()
                .record_index()
                .value()
                .copied()
                .ok_or("physical class owner")
        })
        .collect::<Result<Vec<_>, _>>()?;
    assert!(
        positions.iter().copied().eq(expected),
        "class query reads only the selected physical class"
    );
    assert!(
        matches!(snapshot.availability, DatasetAvailability::Available),
        "selection does not erase declared class family"
    );
    let (Some(expected), [row]) = (expected, rows.as_slice()) else {
        return Ok(());
    };
    let path = matching_row(catalog, CLASSES, expected, row)?;
    catalog.assert_payload(&format!("{path}/scopesVisibleTo/value/0"))?;
    for used in catalog.row_contributors(&path)? {
        match used?.location() {
            SourceLocation::DataForge { record_index, .. } => assert_eq!(
                *record_index, expected,
                "the Full class projection retains its physical owner"
            ),
            SourceLocation::Subresource {
                namespace, indices, ..
            } if namespace == "dataforgeValue" => assert_eq!(
                indices.first(),
                Some(&u64::from(expected)),
                "the selected Full class row excludes sibling bodies"
            ),
            _ => {}
        }
    }
    Ok(())
}

fn verify_registry(
    snapshot: &LocationVocabularySnapshot<'_>,
    catalog: &FixtureCatalogs,
) -> TestResult<()> {
    assert_marker_inventory(&snapshot.source_inventory);
    let LocationVocabularyRows::ClassRegistries(rows) = &snapshot.rows else {
        return Err("typed class register selection".into());
    };
    let [row] = rows.as_slice() else {
        return Err("one selected register".into());
    };
    let [second, dangling, first, repeated, null] = row
        .members()
        .value()
        .ok_or("original register members")?
        .as_slice()
    else {
        return Err("five original member positions".into());
    };
    for (cell, expected) in [
        (second, Some(0)),
        (dangling, None),
        (first, Some(1)),
        (repeated, Some(1)),
    ] {
        assert_eq!(
            cell.value().ok_or("authored Reference")?.resolved_index(),
            expected,
            "original register order and target state"
        );
    }
    assert_eq!(
        null.state(),
        SourceValueState::Null,
        "the original null position remains"
    );
    let path = matching_row(catalog, CLASS_REGISTRIES, CLASS_REGISTRY_INDEX, row)?;
    verify_registry_contributors(catalog, &path)
}

fn verify_registry_contributors(catalog: &FixtureCatalogs, path: &str) -> TestResult<()> {
    for used in catalog.row_contributors(path)? {
        match used?.location() {
            SourceLocation::DataForge {
                record_index,
                field,
            } => assert!(
                *record_index == CLASS_REGISTRY_INDEX
                    || (matches!(*record_index, 0 | 1) && !field.contains("scopesVisibleTo")),
                "registry retains member headers without their class bodies or unrelated Records"
            ),
            SourceLocation::Subresource {
                namespace, indices, ..
            } if namespace == "dataforgeValue" => assert_eq!(
                indices.first(),
                Some(&u64::from(CLASS_REGISTRY_INDEX)),
                "registry body evidence is local to the registry"
            ),
            _ => {}
        }
    }
    Ok(())
}

fn matching_row(
    catalog: &FixtureCatalogs,
    table: &str,
    owner: u32,
    sdk: &impl Serialize,
) -> TestResult<String> {
    let rows = catalog
        .markers
        .pointer(&format!("{table}/rows"))
        .and_then(Value::as_array)
        .ok_or("canonical vocabulary row array")?;
    let (index, row) = rows
        .iter()
        .enumerate()
        .find(|(_, row)| {
            row.pointer("/recordIndex/value").and_then(Value::as_u64) == Some(u64::from(owner))
        })
        .ok_or("canonical physical vocabulary row")?;
    assert_eq!(
        row,
        &serde_json::to_value(sdk)?,
        "the selected marker row matches its physical catalog owner"
    );
    Ok(format!("{table}/rows/{index}"))
}

#[derive(Clone, Copy)]
enum DataForgeStorage {
    Plain,
    Encrypted,
}

fn database() -> DataForgeBuilder {
    const SLOT: &str = "LocationResourceSlot";
    const COUNT: &str = "numberOfResourceSlotsPerEntity";
    const AUTO_CONSUME: &str = "autoConsumeIfPlayerAtLocation";
    fixture::template_database("MissionLocationData")
        .structure(
            TestStruct::new(SLOT)
                .field(COUNT, TestType::Int32)
                .field(AUTO_CONSUME, TestType::Bool),
        )
        .record(
            TestRecord::new(
                0x1086_2000,
                SLOT,
                "LocationResourceSlot.Fixture",
                "libs/foundry/records/fixture_location/resource_slots/fixture.xml",
            )
            .value(COUNT, TestValue::Int32(3))
            .value(AUTO_CONSUME, TestValue::Bool(false)),
        )
}

fn open(storage: DataForgeStorage) -> TestResult<(tempfile::TempDir, Archive)> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("location-vocabulary.p4k");
    let dcb = TestEntry::stored("Data/Game2.dcb", database().build());
    let english = TestEntry::stored(Language::English.global_ini_path(), b"fixture=Unrelated\n");
    let (dataforge, english, key) = match storage {
        DataForgeStorage::Plain => (dcb, english.encrypted(), None),
        DataForgeStorage::Encrypted => (dcb.encrypted(), english, Some(test_key())),
    };
    ArchiveBuilder::new()
        .entry(dataforge)
        .entry(english)
        .write_to(&path)?;
    Ok((directory, Archive::open_with_key(path, key)?))
}

pub(super) fn read_entities(archive: &Archive) -> TestResult<Route> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?
        .with_location_entity_declarations(CatalogRecordSelection::All, None, None, |snapshot| {
            assert_marker_inventory(&snapshot.source_inventory);
            Route::queried_rows(LOCATION_ENTITIES, &snapshot.rows, None)
        })?
}
