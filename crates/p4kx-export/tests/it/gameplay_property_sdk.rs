// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    DisplayTransformationPayload, GameplayPropertySnapshot, PublicNameRef,
    read_gameplay_properties, read_gameplay_properties_from,
};
use p4kx_export::{CatalogError, build_catalog_from};
use p4kx_extraction::{Archive, DataForgeEntry, Language, LocalizationNote};
use p4kx_testkit::{ArchiveBuilder, TestEntry, TestRecord, TestStruct, TestValue};
use serde_json::Value;

use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::health_origin_assertions as proof;
use crate::sdk_fixture_catalogs::assert_marker_inventory;
use crate::{gameplay_v3_support as support, gameplay_v3_values as values};

#[path = "gameplay_property_values.rs"]
mod property_values;

#[test]
fn selected_gameplay_fields_match_catalog_values_and_original_source_uses() -> TestResult {
    let (_folder, archive) = common::open(&values::simple(), DcbOrigin::Encrypted)?;
    let entry = DataForgeEntry::read(&archive)?;
    let snapshot = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?
    .read_gameplay_properties(CatalogRecordSelection::All, None)?;
    let full = build_catalog_from(&archive, &entry, common::options().with_full_provenance())?;
    let mut catalog: Value = serde_json::from_slice(full.json())?;
    support::row(&catalog, 0)?;
    proof::project_marker_tables(
        &mut catalog,
        &["/definitions/gameplayProperties/rows", "/texts/publicNames"],
    )?;
    assert_eq!(snapshot.rows.len(), 1);
    let (row, expected) = (&snapshot.rows[0], proof::at(&catalog, support::FIRST)?);
    assert_eq!(&serde_json::to_value(row)?, expected);
    let transform = row
        .fields
        .display_transformation
        .value()
        .ok_or("transformation")?;
    let node = &transform.nodes[0];
    let Some(DisplayTransformationPayload::Scale { scale }) = node.payload.value() else {
        return Err("source scale transformation".into());
    };
    let key = row
        .fields
        .property_name
        .value()
        .ok_or("original public name reference")?;
    assert_eq!(snapshot.localization_notes, [] as [LocalizationNote; 0]);
    assert_eq!(snapshot.coverage.incomplete_fields, [] as [u32; 0]);
    assert_marker_inventory(&snapshot.source_inventory);
    assert_eq!(
        scale.origin().contains_encrypted_source(),
        Some(true),
        "original scale marker"
    );
    assert_eq!(
        scale.origin().source_uses_refs(),
        [],
        "the marker carries no source uses"
    );
    verify_localized_text(&snapshot, key, &catalog, expected)
}

fn verify_localized_text(
    snapshot: &GameplayPropertySnapshot,
    key: &PublicNameRef,
    catalog: &Value,
    expected: &Value,
) -> TestResult {
    let text = snapshot
        .public_names
        .iter()
        .find(|text| {
            text.id
                .value()
                .is_some_and(|candidate| candidate.as_str() == key.as_str())
        })
        .ok_or("public-name definition referenced by the gameplay field")?;
    let translated = text.translations.value().ok_or("selected translations")?;
    let english = translated.get("en").ok_or("English translation")?;
    let german = translated.get("de").ok_or("German translation")?;
    assert_eq!(
        german.source_text.value().map(AsRef::as_ref),
        Some("Ressource Deutsch"),
        "the exact authored German source text"
    );
    assert_eq!(
        english.display_text.value().map(AsRef::as_ref),
        Some("Resource English"),
        "the resolved English display text"
    );
    assert_eq!(
        &serde_json::to_value(text)?,
        common::text_row(
            catalog,
            "publicNames",
            proof::at(expected, "/propertyName/value")?
        )?,
        "the protected-source marker and both locale forms match the selected public name"
    );
    let origin = english.source_text.origin();
    assert_eq!(
        origin.contains_encrypted_source(),
        Some(true),
        "original English text marker"
    );
    assert_eq!(
        origin.source_uses_refs(),
        [],
        "the marker carries no source uses"
    );
    Ok(())
}

fn localization_selection_archive() -> TestResult<(tempfile::TempDir, Archive)> {
    let database = values::simple()
        .structure(TestStruct::new("OtherRecord"))
        .record(values::record(
            values::FIRST,
            "Second",
            values::scale(TestValue::Single(2.5)),
        ))
        .record(TestRecord::new(
            0xd201,
            "OtherRecord",
            "OtherRecord.Unrelated",
            "libs/foundry/records/unrelated.xml",
        ))
        .record(values::record(
            0xd202,
            "Test_Leftover",
            values::scale(TestValue::Single(3.5)),
        ));
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("fixture.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .entry(
            TestEntry::stored(
                Language::English.global_ini_path(),
                b"resource_name=Locked\n",
            )
            .encrypted(),
        )
        .entry(TestEntry::stored(
            Language::German.global_ini_path(),
            b"resource_name=Ressource\n",
        ))
        .write_to(&path)?;
    Ok((folder, Archive::open(path)?))
}

#[test]
fn gameplay_queries_keep_physical_aliases_and_skip_unselected_languages() -> TestResult {
    let (_folder, archive) = localization_selection_archive()?;
    let entry = DataForgeEntry::read(&archive)?;
    let guid = entry.open()?.record(0).ok_or("first Record")?.guid();
    assert!(matches!(
        read_gameplay_properties_from(
            &archive,
            &entry,
            CatalogRecordSelection::RecordIndex(1),
            CatalogLanguageSelection::AllAvailable,
            None
        ),
        Err(CatalogError::LoadTexts(_))
    ));
    let subset = CatalogLanguageSelection::Selected(&[Language::French, Language::German]);
    let by_guid = read_gameplay_properties_from(
        &archive,
        &entry,
        CatalogRecordSelection::Guid(guid),
        subset,
        None,
    )?;
    let physical: Vec<_> = by_guid
        .rows
        .iter()
        .filter_map(|row| row.source.record_index.value().copied())
        .collect();
    assert_eq!(physical, [0, 1]);
    assert_eq!(
        by_guid.requested_languages,
        [Language::German, Language::French]
    );
    assert_eq!(by_guid.available_languages, [Language::German]);
    let exact = read_gameplay_properties(
        &archive,
        CatalogRecordSelection::RecordIndex(1),
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    assert_eq!(exact.rows.len(), 1);
    assert_eq!(exact.rows[0].source.record_index.value(), Some(&1));
    assert!(!exact.public_names.is_empty());
    for name in &exact.public_names {
        assert!(
            name.translations
                .value()
                .ok_or("translation map")?
                .is_empty()
        );
    }
    Ok(())
}

#[test]
fn scopes_without_admitted_gameplay_properties_skip_localization_payloads() -> TestResult {
    let (_folder, archive) = localization_selection_archive()?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let other = forge.record(2).ok_or("out-of-family Record fixture")?;
    assert_eq!(other.type_name()?, "OtherRecord");
    let leftover = forge.record(3).ok_or("leftover Record fixture")?;
    let missing = "a1000000-0000-4000-8000-000000000099".parse()?;
    let languages = [Language::English, Language::German];
    let selection = CatalogLanguageSelection::Selected(&languages);
    for (record, skipped_leftovers) in [
        (CatalogRecordSelection::RecordIndex(u32::MAX), 0),
        (CatalogRecordSelection::RecordIndex(other.index()), 0),
        (CatalogRecordSelection::Guid(missing), 0),
        (CatalogRecordSelection::Guid(other.guid()), 0),
        (CatalogRecordSelection::RecordIndex(leftover.index()), 1),
        (CatalogRecordSelection::Guid(leftover.guid()), 1),
    ] {
        let result = CatalogQuerySession::from_entry(&archive, &entry, selection, None)?
            .read_gameplay_properties(record, None)?;
        assert!(result.rows.is_empty(), "no projected gameplay property");
        assert!(matches!(
            result.availability,
            DatasetAvailability::Available
        ));
        assert!(result.public_names.is_empty(), "no requested text keys");
        assert_eq!(result.coverage.skipped_leftovers, skipped_leftovers);
        assert_eq!(result.requested_languages, languages);
        assert!(
            result.available_languages.is_empty(),
            "no locale was opened"
        );
        assert!(
            result.localization_notes.is_empty(),
            "no locale was decoded"
        );
        assert_marker_inventory(&result.source_inventory);
    }
    assert_eq!(
        archive.key_demand().snapshot().unread(),
        0,
        "the locked locale was never attempted"
    );
    Ok(())
}
