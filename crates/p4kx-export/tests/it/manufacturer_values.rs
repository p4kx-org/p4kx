// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ManufacturerName,
    ParsedCatalogQueries, RecordValues,
};
use p4kx_extraction::{CancelToken, EvidenceMode, EvidenceStatus, Language};

use super::{DcbOrigin, TestResult, archive_fixture, fixture};
use crate::manufacturer_v3_fixture::{Slot, State};

#[test]
fn values_keep_physical_aliases_and_selected_name_domains() -> TestResult {
    let database = super::alias_database();
    let (_folder, archive) = archive_fixture::open(&database, DcbOrigin::Encrypted)?;
    let selection = CatalogRecordSelection::Guid(fixture::guid(fixture::MAKER).parse()?);
    let languages = [Language::German];
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&languages),
        None,
    )?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    values.with_manufacturer_names(selection, None, |names| -> TestResult {
        assert_eq!(names.requested_languages, languages, "requested languages");
        assert_eq!(names.available_languages, languages, "read locales");
        assert!(
            matches!(names.evidence, EvidenceStatus::Unassessed),
            "preview status"
        );
        check_names(&parsed, selection, &names)
    })??;
    check_definitions(&parsed, selection)
}

fn check_names(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
    names: &RecordValues<'_, ManufacturerName>,
) -> TestResult {
    let [first, alias] = names.rows.as_slice() else {
        return Err("two aliases".into());
    };
    assert_eq!(
        [first.record_index, alias.record_index],
        [0, 1],
        "physical order"
    );
    assert_eq!(first.guid, alias.guid, "same GUID");
    assert!(alias.name.is_none(), "unlocalized alias");
    assert_eq!(
        alias.evidence_mode(),
        EvidenceMode::ValuesOnly,
        "unassessed alias"
    );
    assert!(
        names.game_texts.is_empty(),
        "no descriptions in full-name view"
    );
    let id = first.name.as_ref().ok_or("full name")?;
    let name = names.public_name(id).ok_or("name row")?;
    let translations = name.translations().value().ok_or("translations")?;
    let text = &translations.get("de").ok_or("German label")?.source_text;
    assert_eq!(
        text.origin().evidence_mode(),
        EvidenceMode::ValuesOnly,
        "unassessed name"
    );
    parsed.with_manufacturer_names(selection, None, |checked| -> TestResult {
        assert_eq!(
            checked
                .rows
                .get(1)
                .ok_or("missing checked alias")?
                .evidence_mode(),
            EvidenceMode::Checked,
            "checked alias"
        );
        let other = checked.public_name(id).ok_or("same public ID")?;
        let german = other
            .translations()
            .value()
            .and_then(|texts| texts.get("de"))
            .ok_or("checked label")?;
        assert_eq!(german.source_text.value(), text.value(), "same translation");
        assert_eq!(
            german.source_text.origin().evidence_mode(),
            EvidenceMode::Checked,
            "nested checked query"
        );
        Ok(())
    })?
}

fn check_definitions(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
) -> TestResult {
    parsed
        .values_only()
        .with_manufacturers(selection, None, |snapshot| -> TestResult {
            let [first, alias] = snapshot.rows.as_slice() else {
                return Err("two definitions".into());
            };
            assert_eq!(alias.code().value(), Some(&"ALIAS"), "physical alias code");
            let localization = first.localization().value().ok_or("localization")?;
            let id = localization.description().value().ok_or("description ID")?;
            let text = snapshot.game_text(id).ok_or("protected text")?;
            assert_eq!(
                text.key().origin().evidence_mode(),
                EvidenceMode::ValuesOnly,
                "unassessed description"
            );
            Ok(())
        })?
}

#[test]
fn values_preserve_unreadable_and_invalid_manufacturer_codes() -> TestResult {
    for state in [State::Invalid, State::Unreadable] {
        let database = fixture::state_database(Slot::Code, state);
        let (_folder, archive) = archive_fixture::open(&database, DcbOrigin::Plain)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let selection = CatalogRecordSelection::RecordIndex(0);
        let checked = parsed.with_manufacturers(selection, None, |rows| {
            assert_eq!(rows.coverage.incomplete_fields, [0], "checked defect");
            rows.rows[0].code().state()
        })?;
        parsed
            .values_only()
            .with_manufacturers(selection, None, |values| {
                let code = values.rows[0].code();
                assert_eq!(code.state(), checked, "same error state");
                assert!(code.value().is_none(), "no invented code");
                assert_eq!(
                    code.origin().evidence_mode(),
                    EvidenceMode::ValuesOnly,
                    "unassessed code"
                );
            })?;
    }
    Ok(())
}

#[test]
fn values_preserve_language_errors_and_cancel_before_callback() -> TestResult {
    let (_folder, archive) = super::locked_locale_archive()?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    values.with_manufacturer_names(
        CatalogRecordSelection::RecordIndex(u32::MAX),
        None,
        |rows| {
            assert!(rows.rows.is_empty(), "missing record");
            assert!(rows.available_languages.is_empty(), "no locale demand");
        },
    )?;
    assert_eq!(
        archive.key_demand().snapshot().unread(),
        0,
        "locked locale unopened"
    );
    let selection = CatalogRecordSelection::RecordIndex(0);
    assert!(
        matches!(
            values.with_manufacturers(selection, None, |_| ()),
            Err(CatalogError::LoadTexts(_))
        ),
        "locked locale"
    );
    let token = CancelToken::new();
    token.cancel();
    assert!(
        matches!(
            values.with_manufacturer_names(selection, Some(&token), |_| panic!("cancelled visit")),
            Err(CatalogError::Cancelled)
        ),
        "cancellation"
    );
    Ok(())
}
