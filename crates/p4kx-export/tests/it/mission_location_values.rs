// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
    MissionLocationTemplateSnapshot, MissionLocationTemplateValues, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, EvidenceMode, EvidenceStatus, Language};
use p4kx_testkit::{ArchiveBuilder, TestEntry};

use crate::commodity_v3_fixture::{self, TestResult};
use crate::spawns_fixture;

use crate::sdk_marker_values as markers;

pub(crate) fn check(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
    checked: &MissionLocationTemplateSnapshot<'_>,
) -> TestResult {
    parsed
        .values_only()
        .with_mission_location_templates(selection, None, |values| {
            assert!(
                matches!(values.evidence, EvidenceStatus::Unassessed),
                "values-only read"
            );
            assert_eq!(values.build, checked.build, "Archive build");
            assert_eq!(
                serde_json::to_value(values.availability)?,
                serde_json::to_value(checked.availability)?,
                "template declaration"
            );
            assert_eq!(
                values.selection.unreadable_headers, checked.coverage.unreadable_headers,
                "headers"
            );
            assert_eq!(
                values.selection.unreadable_bodies, checked.coverage.unreadable_bodies,
                "bodies"
            );
            assert_eq!(
                values.selection.skipped_leftovers, checked.coverage.skipped_leftovers,
                "leftovers"
            );
            assert_eq!(
                values.tag_issues, checked.tag_issues,
                "observed Tag graph issues"
            );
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
                "locale diagnostics"
            );
            markers::check(&checked.game_texts, &values.game_texts)?;
            markers::check(&checked.rows, &values.rows)
        })?
}

fn check_location_text(values: &MissionLocationTemplateValues<'_>) -> TestResult {
    let [row] = values.rows.as_slice() else {
        return Err("one selected template".into());
    };
    let names = row.names().value().ok_or("authored names")?;
    let [first, repeated, placeholder] = names.as_slice() else {
        return Err("three name slots".into());
    };
    let first = first.value().ok_or("first name")?;
    let id = first.display_name.value().ok_or("protected reference")?;
    assert_eq!(
        repeated.value().and_then(|name| name.display_name.value()),
        Some(id),
        "same text key"
    );
    assert!(
        placeholder
            .value()
            .is_some_and(|name| name.display_name.value().is_none()),
        "placeholder"
    );
    let tag = first.tag.path()?;
    assert_eq!(
        tag.origin().evidence_mode(),
        EvidenceMode::ValuesOnly,
        "unassessed path"
    );
    assert_eq!(
        tag.value().ok_or("tag path")?.to_string(),
        "Missions.Hijacked",
        "resolved path"
    );
    let text = values.game_text(id).ok_or("selected text")?;
    let translations = text.translations().value().ok_or("selected translations")?;
    let french = &translations.get("fr").ok_or("French name")?.source_text;
    assert_eq!(
        french.value().map(AsRef::as_ref),
        Some("Site de mission"),
        "French translation"
    );
    assert_eq!(
        french.origin().contains_encrypted_source(),
        None,
        "no encryption assertion"
    );
    assert!(
        !french.origin().source_set_complete(),
        "no completeness assertion"
    );
    Ok(())
}

#[test]
fn mission_location_values_resolve_protected_names_and_tags_on_a_shared_session() -> TestResult {
    let directory = tempfile::tempdir()?;
    let archive = Archive::open_with_key(
        spawns_fixture::write_archive(directory.path())?,
        Some(p4kx_testkit::test_key()),
    )?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let selection = CatalogRecordSelection::Guid(
        commodity_v3_fixture::guid(spawns_fixture::LOCATION_A).parse()?,
    );
    session.with_localized_queries(None, |parsed| -> TestResult {
        parsed
            .values_only()
            .with_mission_location_templates(selection, None, |values| {
                check_location_text(&values)
            })??;
        parsed.with_mission_location_templates(selection, None, |checked| {
            let row = checked.rows.first().ok_or("checked location")?;
            assert_eq!(
                row.disabled().origin().contains_encrypted_source(),
                Some(true),
                "checked read remains encrypted"
            );
            check(parsed, selection, &checked)
        })?
    })
}

#[test]
fn mission_location_values_require_the_requested_locale_for_an_admitted_template() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("locked.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(
            "Data/Game2.dcb",
            spawns_fixture::database().build(),
        ))
        .entry(
            TestEntry::stored(Language::English.global_ini_path(), b"place_name=Fixture\n")
                .encrypted(),
        )
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    assert!(
        matches!(
            parsed.values_only().with_mission_location_templates(
                CatalogRecordSelection::All,
                None,
                |_| panic!("locked locale must prevent a visit"),
            ),
            Err(CatalogError::LoadTexts(_))
        ),
        "values-only keeps locale access checks"
    );
    Ok(())
}
