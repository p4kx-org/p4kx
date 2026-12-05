// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, MissionTypeSnapshot,
};
use p4kx_export::{CatalogOptions, Language};
use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_testkit::TestType;

use super::super::MISSION_TYPES;
use super::{
    Route, TestResult,
    fixture_catalogs::{FixtureCatalogs, assert_marker_inventory},
};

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
        Route::queried_rows(
            MISSION_TYPES,
            &snapshot.rows,
            "encrypted synthetic producer parity available; installed producer parity open",
        )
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
