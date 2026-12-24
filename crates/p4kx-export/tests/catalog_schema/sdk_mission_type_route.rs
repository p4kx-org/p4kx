// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, MissionType,
    MissionTypeSnapshot, RecordValues,
};
use p4kx_export::{CatalogOptions, Language};
use p4kx_extraction::{Archive, DataForgeEntry, EvidenceStatus, SourceValueState};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue,
};

use super::super::MISSION_TYPES;
use super::fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};
use super::{Route, TestResult, record_values};
use crate::sdk_marker_values as markers;

#[path = "../it/mission_type_fixture.rs"]
mod fixture;

pub(super) fn read() -> TestResult<Route> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("synthetic-mission-types.p4k");
    fixture::write(&path, TestType::Locale)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let entry = DataForgeEntry::read(&archive)?;
    let options = CatalogOptions::new(UNIX_EPOCH);
    let catalog = FixtureCatalogs::build(&archive, &entry, options)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?;
    let parsed = session.parsed(None)?;
    parsed.with_mission_types(CatalogRecordSelection::RecordIndex(1), None, |snapshot| {
        let [row] = snapshot.rows.as_slice() else {
            return Err("one physical mission type".into());
        };
        assert_eq!(
            row.header().record_index().value(),
            Some(&1),
            "physical selection excludes other mission types",
        );
        assert_eq!(
            row.type_name().value(),
            None,
            "the placeholder is not promoted to a protected name reference",
        );
        let [] = snapshot.game_texts.as_slice() else {
            return Err("unselected names do not enter the query result".into());
        };
        Ok::<(), Box<dyn std::error::Error>>(())
    })??;
    parsed.with_mission_types(CatalogRecordSelection::All, None, |snapshot| {
        let expected = catalog
            .markers
            .pointer("/definitions/missionTypes/rows")
            .ok_or("canonical mission type rows")?;
        assert_eq!(
            &serde_json::to_value(&snapshot.rows)?,
            expected,
            "typed SDK rows match the exact Catalog rows",
        );
        assert_eq!(
            catalog.markers.pointer("/texts/gameTexts"),
            Some(&serde_json::to_value(&snapshot.game_texts)?),
            "the protected-text link resolves to the same localized source values",
        );
        verify_selected_name(&snapshot, &catalog)?;
        Route::queried_rows(MISSION_TYPES, &snapshot.rows, None)
    })?
}

fn verify_selected_name(
    snapshot: &MissionTypeSnapshot<'_>,
    catalogs: &FixtureCatalogs,
) -> TestResult {
    let [first, ..] = snapshot.rows.as_slice() else {
        return Err("at least one authored mission type".into());
    };
    assert_eq!(
        snapshot.available_languages.as_slice(),
        &[Language::English, Language::French],
        "only the installed fixture languages are available",
    );
    let guid = first.header().guid();
    let name = first.type_name();
    assert_marker_inventory(&snapshot.source_inventory);
    for (field, origin) in [("guid", guid.origin()), ("typeName", name.origin())] {
        assert_eq!(
            origin.contains_encrypted_source(),
            Some(true),
            "both the GUID and name cite the encrypted DataForge payload",
        );
        assert!(
            origin.source_set_complete() && origin.source_uses_refs().is_empty(),
            "a complete public encryption marker has no detailed uses",
        );
        let path = format!("{MISSION_TYPES}/rows/0/{field}");
        catalogs.assert_payload(&path)?;
    }
    let name = name.value().ok_or("protected name reference")?;
    let text = snapshot.game_text(name).ok_or("protected name text")?;
    assert_eq!(
        text.key().value().copied(),
        Some("@fixture_type"),
        "the selected name resolves to the authored key",
    );
    Ok(())
}

#[test]
fn mission_type_values_keep_protected_names_placeholders_and_physical_selection() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("mission-type-values.p4k");
    for storage in [TestType::Locale, TestType::String] {
        fixture::write(&path, storage)?;
        let archive = Archive::open_with_key(&path, Some(p4kx_testkit::test_key()))?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
        let parsed = session.parsed(None)?;
        session.with_localized_queries(None, |shared| -> TestResult {
            for selection in [
                CatalogRecordSelection::All,
                CatalogRecordSelection::RecordIndex(1),
                CatalogRecordSelection::RecordIndex(u32::MAX),
            ] {
                parsed.with_mission_types(selection, None, |checked| -> TestResult {
                    shared
                        .values_only()
                        .with_mission_types(selection, None, |values| {
                            check_values(&checked, &values)
                        })?
                })??;
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn nested_locale_cannot_supply_a_missing_or_unreadable_root_name() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("nested.p4k");
    for (root, expected) in [
        (None, SourceValueState::Absent),
        (
            Some(TestValue::Raw((u32::MAX - 1).to_le_bytes().to_vec())),
            SourceValueState::Unreadable,
        ),
        (Some(TestValue::text("@root")), SourceValueState::Present),
    ] {
        ArchiveBuilder::new()
            .entry(TestEntry::stored(
                "Data/Game2.dcb",
                type_with_nested_key(root),
            ))
            .write_to(&path)?;
        let archive = Archive::open(&path)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let all = CatalogRecordSelection::All;
        parsed.with_mission_types(all, None, |checked| -> TestResult {
            let [row] = checked.rows.as_slice() else {
                return Err("expected one mission type with a nested name".into());
            };
            assert_eq!(
                row.type_name().state(),
                expected,
                "only the root field supplies the name"
            );
            if let Some(name) = row.type_name().value() {
                let text = checked.game_text(name).ok_or("root text")?;
                assert_eq!(
                    text.key().value().copied(),
                    Some("@root"),
                    "nested key came first"
                );
            } else {
                assert!(
                    checked.game_texts.is_empty(),
                    "nested text remains unselected"
                );
            }
            parsed
                .values_only()
                .with_mission_types(all, None, |values| check_values(&checked, &values))?
        })??;
    }
    Ok(())
}

fn type_with_nested_key(root: Option<TestValue>) -> Vec<u8> {
    const NAME: &str = "LocalisedTypeName";
    const NESTED: &str = "NestedName";
    let mut structure =
        TestStruct::new("MissionType").field("nested", TestType::Class(NESTED.to_owned()));
    let mut record = TestRecord::new(
        1,
        "MissionType",
        "MissionType.missiontype.fixture",
        "libs/foundry/records/missiontype/fixture.xml",
    )
    .value(
        "nested",
        TestValue::Struct(TestInstance::new(NESTED).value(NAME, TestValue::text("@nested"))),
    );
    if let Some(root) = root {
        structure = structure.field(NAME, TestType::Locale);
        record = record.value(NAME, root);
    }
    DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new(NESTED).field(NAME, TestType::Locale))
        .structure(structure)
        .record(record)
        .build()
}

fn check_values(
    checked: &MissionTypeSnapshot<'_>,
    values: &RecordValues<'_, MissionType<'_>>,
) -> TestResult {
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "type evidence"
    );
    record_values::check_selection(&checked.coverage, &values.selection);
    record_values::check_availability(checked.availability, values.availability)?;
    assert_eq!(values.build, checked.build, "Archive build");
    assert_eq!(
        values.requested_languages, checked.requested_languages,
        "requested locales"
    );
    assert_eq!(
        values.available_languages, checked.available_languages,
        "read locales"
    );
    assert_eq!(
        values.localization_notes, checked.localization_notes,
        "localization notes"
    );
    markers::check(&checked.rows, &values.rows)?;
    markers::check(&checked.game_texts, &values.game_texts)?;
    for row in &values.rows {
        if let Some(name) = row.type_name().value() {
            assert!(values.game_text(name).is_some(), "selected name resolves");
        }
    }
    Ok(())
}
