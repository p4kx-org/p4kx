// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::starmap::{
    NavigationData, NavigationTargetValues, NavigationTargets, StarmapDefinitionFamily,
    StarmapDefinitionRows, StarmapDefinitionSelection,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::{CancelToken, DataForgeEntry, EvidenceStatus, Guid, Language};
use p4kx_testkit::{TestEntry, TestRecord, TestStruct, TestType, TestValue};

use super::{TestResult, fixture};
use crate::sdk_marker_values;

#[test]
fn starmap_values_keep_localized_definitions_aliases_and_empty_selections() -> TestResult {
    let (_folder, archive) = super::open_readable_fixture()?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    for family in [
        StarmapDefinitionFamily::Objects,
        StarmapDefinitionFamily::Types,
        StarmapDefinitionFamily::Presets,
        StarmapDefinitionFamily::Amenities,
        StarmapDefinitionFamily::ArMarkerConfigurations,
    ] {
        for records in [
            CatalogRecordSelection::All,
            CatalogRecordSelection::RecordIndex(u32::MAX),
        ] {
            compare(&parsed, StarmapDefinitionSelection::new(family, records))?;
        }
    }
    Ok(())
}

fn compare(parsed: &ParsedCatalogQueries<'_>, selection: StarmapDefinitionSelection) -> TestResult {
    use StarmapDefinitionRows as Rows;
    parsed
        .values_only()
        .with_starmap_definitions(selection, None, |values| {
            assert!(
                matches!(values.evidence, EvidenceStatus::Unassessed),
                "selection"
            );
            parsed.with_starmap_definitions(selection, None, |checked| -> TestResult {
                assert_eq!(values.build, checked.build, "Archive identity");
                assert_eq!(
                    std::mem::discriminant(&values.availability),
                    std::mem::discriminant(&checked.availability),
                    "schema"
                );
                assert_eq!(values.selection, checked.coverage, "observed field issues");
                assert_eq!(
                    values.requested_languages, checked.requested_languages,
                    "locale policy"
                );
                assert_eq!(
                    values.available_languages, checked.available_languages,
                    "locale reads"
                );
                assert_eq!(
                    values.localization_notes, checked.localization_notes,
                    "locale failures"
                );
                sdk_marker_values::check(&checked.game_texts, &values.game_texts)?;
                sdk_marker_values::check(&checked.public_names, &values.public_names)?;
                match (checked.rows, values.rows) {
                    (Rows::Objects(a), Rows::Objects(b)) => sdk_marker_values::check(&a, &b),
                    (Rows::Types(a), Rows::Types(b)) => sdk_marker_values::check(&a, &b),
                    (Rows::Presets(a), Rows::Presets(b)) => sdk_marker_values::check(&a, &b),
                    (Rows::Amenities(a), Rows::Amenities(b)) => sdk_marker_values::check(&a, &b),
                    (Rows::ArMarkerConfigurations(a), Rows::ArMarkerConfigurations(b)) => {
                        sdk_marker_values::check(&a, &b)
                    }
                    _ => Err("definition family changed".into()),
                }
            })
        })??
}

#[test]
fn marker_values_retain_field_failures_without_reading_locales() -> TestResult {
    let marker =
        TestStruct::new(fixture::MARKER_DECL).field("allowScreenSpaceGrouping", TestType::Bool);
    let broken = TestRecord::new(
        fixture::MARKER,
        fixture::MARKER_DECL,
        "Marker_Configuration.Broken",
        "marker/broken.xml",
    )
    .value("allowScreenSpaceGrouping", TestValue::Raw(vec![2]));
    let database = p4kx_testkit::DataForgeBuilder::new()
        .version(8)
        .structure(marker)
        .record(broken);
    let (_folder, archive) = super::open_dataforge_fixture(broken_locale(), database.build())?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let selection = StarmapDefinitionSelection::new(
        StarmapDefinitionFamily::ArMarkerConfigurations,
        CatalogRecordSelection::All,
    );
    compare(&parsed, selection)?;
    parsed
        .values_only()
        .with_starmap_definitions(selection, None, |values| {
            assert_eq!(values.selection.incomplete_fields, [0], "invalid Boolean");
            assert!(
                values.available_languages.is_empty(),
                "marker definitions ignore locales"
            );
        })?;
    Ok(())
}

fn broken_locale() -> TestEntry {
    TestEntry::stored(Language::German.global_ini_path(), b"broken").with_uncompressed_size(8)
}

#[test]
fn starmap_values_check_selected_locales_and_cancellation() -> TestResult {
    let (_folder, archive) = super::open_fixture(broken_locale())?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let selection = StarmapDefinitionSelection::new(
        StarmapDefinitionFamily::Presets,
        CatalogRecordSelection::All,
    );
    assert!(
        matches!(
            parsed
                .values_only()
                .with_starmap_definitions(selection, None, |_| ()),
            Err(CatalogError::LoadTexts(_))
        ),
        "selected locale fails"
    );
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(
        matches!(
            parsed
                .values_only()
                .with_starmap_definitions(selection, Some(&cancel), |_| ()),
            Err(CatalogError::Cancelled)
        ),
        "cancel before localization"
    );
    Ok(())
}

#[test]
fn navigation_values_keep_direct_types_and_sparse_candidates() -> TestResult {
    let (_folder, archive) = super::open_readable_fixture()?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let guid = |path| {
        forge
            .records()
            .find(|row| row.record_path().ok() == Some(path))
            .map(|row| row.guid())
            .ok_or("physical target")
    };
    let preset = guid("selected/preset/first")?;
    let excluded = guid("libs/foundry/records/starmap/arena/fixture")?;
    let missing = Guid::from_stored([0xfe; 16]);
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?;
    let parsed = session.parsed(None)?;
    let ids = [preset, preset, excluded, missing];
    let values = parsed.values_only().read_navigation_targets(&ids, None)?;
    let checked = parsed.read_navigation_targets(&ids, None)?;
    check_candidates(&checked, &values, preset, excluded, missing)?;
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(
        matches!(
            parsed
                .values_only()
                .read_navigation_targets(&ids, Some(&cancel)),
            Err(CatalogError::Cancelled)
        ),
        "cancel before target read"
    );
    Ok(())
}

fn check_candidates(
    checked: &NavigationTargets,
    values: &NavigationTargetValues,
    preset: Guid,
    excluded: Guid,
    missing: Guid,
) -> TestResult {
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "targets"
    );
    assert!(
        matches!(values.candidates(missing), Some([])),
        "queried GUID"
    );
    assert!(
        values.candidates(Guid::default()).is_none(),
        "unqueried GUID"
    );
    let [row] = values.candidates(preset).ok_or("preset")? else {
        return Err("one preset".into());
    };
    let kind = row
        .data
        .settings()
        .and_then(|settings| settings.object_type.value())
        .and_then(|link| link.guid().into_value())
        .ok_or("direct object type")?;
    let [outside] = values.candidates(excluded).ok_or("excluded")? else {
        return Err("one excluded candidate".into());
    };
    assert!(matches!(outside.data, NavigationData::Excluded), "PU scope");
    assert_eq!(
        serde_json::to_value(outside)?
            .get("evidence")
            .and_then(serde_json::Value::as_str),
        Some("unassessed"),
        "sparse row"
    );
    for id in [preset, kind] {
        let [a] = checked.candidates(id).ok_or("checked")? else {
            return Err("one checked record".into());
        };
        let [b] = values.candidates(id).ok_or("values")? else {
            return Err("one unassessed record".into());
        };
        assert_eq!(a.record_index, b.record_index, "physical index");
        assert_eq!(a.incomplete_fields, b.incomplete_fields, "field issues");
        sdk_marker_values::check(&[&a.data], &[&b.data])?;
    }
    Ok(())
}
