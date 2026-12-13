// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::CatalogOptions;
use p4kx_export::catalog_queries::starmap::{
    ArMarkerConfiguration, StarmapDefinitionFamily, StarmapDefinitionRows,
    StarmapDefinitionSelection, StarmapDefinitionSnapshot,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{DataForgeEntry, Language, SourceValueState};
use p4kx_testkit::{DataForgeBuilder, TestEntry, TestRecord, TestStruct};
use serde_json::json;

use crate::sdk_fixture_catalogs::FixtureCatalogs;

use super::{Route, TestResult, fixture};

const DATASET: &str = "/definitions/arMarkerConfigurations";
const FAMILY: StarmapDefinitionFamily = StarmapDefinitionFamily::ArMarkerConfigurations;

pub(super) fn verify(
    catalog: &FixtureCatalogs,
    snapshot: &StarmapDefinitionSnapshot<'_>,
    rows: &[ArMarkerConfiguration<'_>],
) -> TestResult<Route> {
    let [first, second] = rows else {
        return Err("two physical AR marker configurations".into());
    };
    for row in rows {
        super::verify_encrypted_header(row.header());
    }
    assert_eq!(
        first.header().guid().value(),
        second.header().guid().value(),
        "the fixture repeats one GUID on two different physical declarations"
    );
    let first_index = first
        .header()
        .record_index()
        .value()
        .ok_or("first physical owner")?;
    let second_index = second
        .header()
        .record_index()
        .value()
        .ok_or("second physical owner")?;
    assert!(
        first_index < second_index,
        "equal GUIDs retain physical order"
    );
    for row in rows {
        let [authored] = row.authored_fields().roots() else {
            return Err("one other authored member on this marker configuration".into());
        };
        assert_eq!(
            authored.name().value(),
            Some(&"fixtureDisplaySize"),
            "the independent numeric source member survives without repeating the typed flag"
        );
    }
    assert!(
        rows.iter()
            .any(|row| row.allow_screen_space_grouping().value() == Some(&true)),
        "explicit grouping permission is retained"
    );
    assert!(
        rows.iter()
            .any(|row| row.allow_screen_space_grouping().value() == Some(&false)),
        "explicit grouping refusal is retained"
    );
    super::verify_table(catalog, DATASET, snapshot.availability, rows)
}

#[test]
fn ar_marker_query_keeps_aliased_guids_and_ignores_unrelated_locale_errors() -> TestResult {
    let german = b"shared=Unreadable\n";
    let (_folder, archive) = super::open_fixture(
        TestEntry::stored(Language::German.global_ini_path(), german)
            .with_uncompressed_size(u64::try_from(german.len())? + 1),
    )?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let guid = forge
        .records()
        .find(|record| record.type_name().ok() == Some(fixture::MARKER_DECL))
        .ok_or("a physical marker fixture record")?
        .guid();
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[Language::German]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    let selection = StarmapDefinitionSelection::new(FAMILY, CatalogRecordSelection::Guid(guid));
    let false_index = parsed.with_starmap_definitions(selection, None, |snapshot| {
        assert_eq!(
            snapshot.requested_languages,
            [Language::German],
            "the query retains the requested language policy"
        );
        assert!(
            snapshot.available_languages.is_empty() && snapshot.localization_notes.is_empty(),
            "a marker query does not read unrelated locale payloads"
        );
        assert!(
            snapshot.coverage.incomplete_fields.is_empty(),
            "the physical marker scope projects without field failures"
        );
        let StarmapDefinitionRows::ArMarkerConfigurations(rows) = snapshot.rows else {
            return Err("expected AR marker configuration rows");
        };
        assert_eq!(rows.len(), 2, "one GUID selects both physical owners");
        rows.iter()
            .find(|row| row.allow_screen_space_grouping().value() == Some(&false))
            .and_then(|row| row.header().record_index().value().copied())
            .ok_or("physical index of the disabled configuration")
    })??;
    let selection =
        StarmapDefinitionSelection::new(FAMILY, CatalogRecordSelection::RecordIndex(false_index));
    parsed.with_starmap_definitions(selection, None, |snapshot| -> TestResult {
        let StarmapDefinitionRows::ArMarkerConfigurations(rows) = snapshot.rows else {
            return Err("expected exact AR marker configuration".into());
        };
        let [row] = rows.as_slice() else {
            return Err("one selected physical owner".into());
        };
        assert_eq!(
            row.allow_screen_space_grouping().value(),
            Some(&false),
            "an exact selection returns the authored false flag"
        );
        Ok(())
    })?
}

#[test]
fn old_ar_marker_configurations_preserve_undeclared_grouping() -> TestResult {
    let dataforge = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new(fixture::MARKER_DECL))
        .record(TestRecord::new(
            fixture::MARKER,
            fixture::MARKER_DECL,
            "Marker_Configuration.Older",
            "outside/marker/older.xml",
        ));
    let (_folder, archive) = super::open_dataforge_fixture(
        TestEntry::stored(Language::German.global_ini_path(), b""),
        dataforge.build(),
    )?;
    let entry = DataForgeEntry::read(&archive)?;
    let catalog = FixtureCatalogs::build(&archive, &entry, CatalogOptions::new(UNIX_EPOCH))?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?;
    let selection = StarmapDefinitionSelection::new(FAMILY, CatalogRecordSelection::All);
    session.with_starmap_definitions(selection, None, |snapshot| -> TestResult {
        let StarmapDefinitionRows::ArMarkerConfigurations(rows) = &snapshot.rows else {
            return Err("expected AR marker configuration rows".into());
        };
        let [row] = rows.as_slice() else {
            return Err("one older physical marker configuration".into());
        };
        assert_eq!(
            row.allow_screen_space_grouping().state(),
            SourceValueState::Absent,
            "an undeclared grouping flag stays absent"
        );
        assert_eq!(
            row.allow_screen_space_grouping().value(),
            None,
            "no default value is assigned to an undeclared field"
        );
        assert!(
            snapshot.coverage.incomplete_fields.is_empty(),
            "the physical marker scope projects without field failures"
        );
        assert_eq!(
            catalog.markers.pointer(DATASET),
            Some(&json!({"availability": snapshot.availability, "rows": rows})),
            "older Catalog and SDK preserve the same field state"
        );
        catalog.assert_row_sources(&format!("{DATASET}/rows/0"))
    })?
}
