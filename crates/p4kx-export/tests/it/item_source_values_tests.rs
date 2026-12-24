// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::{EquipmentSnapshot, EquipmentValues};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_export::{CatalogError, ItemClass};
use p4kx_extraction::{CancelToken, EvidenceMode, EvidenceStatus, Language};
use serde::Serialize;

use super::fixture::{self, Layout};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::variants_fixture::item_rank;

use crate::sdk_marker_values as markers;

fn parity<Dependencies>(
    checked: &EquipmentSnapshot<'_, impl Serialize, Dependencies>,
    values: &EquipmentValues<'_, impl Serialize>,
) -> TestResult {
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "explicit opt-in"
    );
    assert_eq!(values.build.as_ref(), checked.build(), "Archive build");
    assert_eq!(
        serde_json::to_value(values.availability)?,
        serde_json::to_value(checked.availability())?,
        "declaration availability"
    );
    assert_eq!(
        values.selection.unreadable_headers,
        checked.coverage().unreadable_headers,
        "physical header failures"
    );
    assert_eq!(
        values.selection.unreadable_bodies,
        checked.coverage().unreadable_bodies,
        "physical body failures"
    );
    assert_eq!(
        values.selection.skipped_leftovers,
        checked.coverage().skipped_leftovers,
        "excluded Records"
    );
    assert_eq!(
        values.localization_notes,
        checked.localization_notes(),
        "semantic English diagnostics"
    );
    assert!(
        values.public_names.is_empty() && values.game_texts.is_empty(),
        "no presentation texts"
    );
    assert!(
        values.requested_languages.is_empty() && values.available_languages.is_empty(),
        "no translation tables"
    );
    markers::check(checked.rows(), &values.rows)
}

#[test]
fn item_values_keep_physical_aliases_and_english_classification() -> TestResult {
    let (_folder, archive) = fixture::aliases_with_notes()?;
    for language in [Language::German, Language::English] {
        let session = CatalogQuerySession::open(
            &archive,
            CatalogLanguageSelection::Selected(&[language]),
            None,
        )?;
        session.with_localized_queries(None, check_localized_items)?;
    }
    Ok(())
}

fn check_localized_items(parsed: &ParsedCatalogQueries<'_>) -> TestResult {
    let values = parsed.values_only();
    let selection = CatalogRecordSelection::Guid(common::guid(fixture::OWNER).parse()?);
    values.with_item_sources(selection, None, |result| -> TestResult {
        let [note] = result.localization_notes.as_slice() else {
            return Err("only English diagnostics for classification".into());
        };
        assert_eq!(
            note.path(),
            Language::English.global_ini_path(),
            "English notes"
        );
        assert_eq!(note.skipped(), 1, "one malformed classification line");
        let [first, second] = result.rows.as_slice() else {
            return Err("two physical aliases".into());
        };
        assert_eq!(
            first.item_class().value(),
            Some(&ItemClass::Military),
            "first English description"
        );
        assert_eq!(
            second.item_class().value(),
            Some(&ItemClass::Stealth),
            "second English description"
        );
        assert_eq!(
            first.item_class().origin().evidence_mode(),
            EvidenceMode::ValuesOnly,
            "unassessed class"
        );
        parsed.with_item_sources(selection, None, |checked| {
            let [owner, _] = checked.rows() else {
                return Err("two checked aliases".into());
            };
            assert_eq!(
                owner.item_class().origin().contains_encrypted_source(),
                Some(true),
                "nested checked query keeps the encrypted English marker"
            );
            parity(&checked, &result)
        })?
    })??;
    values.with_item_sources(
        CatalogRecordSelection::RecordIndex(u32::MAX),
        None,
        |result| {
            assert!(
                result.localization_notes.is_empty(),
                "empty selection skips English"
            );
        },
    )?;
    parsed.with_items(selection, None, |checked| {
        values.with_items(selection, None, |result| parity(&checked, &result))?
    })??;
    Ok(())
}

#[test]
fn item_values_keep_unfiltered_ranks_and_tied_physical_targets() -> TestResult {
    let (_folder, archive) = common::open(&item_rank::database(), DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    for selection in [
        CatalogRecordSelection::All,
        CatalogRecordSelection::RecordIndex(item_rank::SELECTED_RECORD_INDEX),
        CatalogRecordSelection::Guid(common::guid(item_rank::BASE_GUID).parse()?),
        CatalogRecordSelection::RecordIndex(u32::MAX),
    ] {
        parsed.with_items(selection, None, |checked| {
            parsed
                .values_only()
                .with_items(selection, None, |result| -> TestResult {
                    parity(&checked, &result)?;
                    if matches!(
                        selection,
                        CatalogRecordSelection::RecordIndex(item_rank::SELECTED_RECORD_INDEX)
                    ) {
                        let [item] = result.rows.as_slice() else {
                            return Err("one selected physical variant".into());
                        };
                        let target = item.variant_of().value().ok_or("ranked physical base")?;
                        assert_eq!(
                            target.target_record_index().value(),
                            Some(&item_rank::BASE_RECORD_INDEX),
                            "first physical alias wins the rank tie"
                        );
                        assert_eq!(
                            item.default_mount_editability().origin().evidence_mode(),
                            EvidenceMode::ValuesOnly,
                            "default mount field skips optional origins"
                        );
                    }
                    Ok(())
                })?
        })??;
    }
    Ok(())
}

#[test]
fn item_values_keep_malformed_first_occurrences_and_playability_states() -> TestResult {
    for layout in [
        Layout::NullFirst,
        Layout::UnreadableFirst,
        Layout::UnknownPrefix,
        Layout::UnknownSuffix,
        Layout::InvalidShopName,
        Layout::InvalidName,
        Layout::InvalidUnusedName,
        Layout::Foreign,
        Layout::Player,
        Layout::Mission,
    ] {
        let (_folder, archive) = fixture::open(layout, DcbOrigin::Plain, false, false)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let values = parsed.values_only();
        let selection = CatalogRecordSelection::RecordIndex(0);
        parsed.with_item_sources(selection, None, |checked| {
            values.with_item_sources(selection, None, |result| parity(&checked, &result))?
        })??;
        parsed.with_items(selection, None, |checked| {
            values.with_items(selection, None, |result| parity(&checked, &result))?
        })??;
    }
    Ok(())
}

#[test]
fn item_values_honor_cancellation_around_callbacks() -> TestResult {
    let (_folder, archive) = fixture::open(Layout::Normal, DcbOrigin::Plain, false, false)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let all = CatalogRecordSelection::All;
    let cancelled = CancelToken::new();
    cancelled.cancel();
    let result: Result<(), CatalogError> = values.with_item_sources(all, Some(&cancelled), |_| {
        panic!("pre-cancelled query must not call its visitor")
    });
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "pre-cancelled source query"
    );
    let token = CancelToken::new();
    let result = values.with_items(all, Some(&token), |_| token.cancel());
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "callback cancellation prevents a completed query"
    );
    Ok(())
}
