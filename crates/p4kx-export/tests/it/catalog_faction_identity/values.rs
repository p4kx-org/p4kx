// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::faction_identities::{
    FactionIdentityDefinition, FactionIdentitySnapshot,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
    SourcePayload,
};
use p4kx_extraction::{CancelToken, EvidenceStatus, Guid, SourceValueState};
use p4kx_testkit::TestType;

use super::fixture;
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::sdk_marker_values;

pub(super) fn check_selections(
    parsed: &ParsedCatalogQueries<'_>,
    duplicate: Guid,
    index: u32,
) -> TestResult {
    for selection in [
        CatalogRecordSelection::All,
        CatalogRecordSelection::Guid(duplicate),
        CatalogRecordSelection::RecordIndex(index),
        CatalogRecordSelection::RecordIndex(0),
    ] {
        parsed.with_faction_identities(selection, None, |checked| {
            compare(parsed, selection, &checked)
        })??;
    }
    Ok(())
}

fn compare(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
    checked: &FactionIdentitySnapshot<'_>,
) -> TestResult {
    parsed
        .values_only()
        .with_faction_identities(selection, None, |view| -> TestResult {
            assert!(
                matches!(view.evidence, EvidenceStatus::Unassessed),
                "identity evidence"
            );
            assert_eq!(
                view.requested_languages, checked.requested_languages,
                "requested locales"
            );
            assert_eq!(
                view.available_languages, checked.available_languages,
                "available locales"
            );
            assert_eq!(
                view.localization_notes, checked.localization_notes,
                "locale diagnostics"
            );
            assert_eq!(
                view.selection.unreadable_headers, checked.coverage.unreadable_headers,
                "header failures"
            );
            assert!(
                view.public_names.is_empty(),
                "identity names stay protected"
            );
            sdk_marker_values::check(&checked.rows, &view.rows)?;
            sdk_marker_values::check(&checked.game_texts, &view.game_texts)
        })?
}

#[test]
fn identity_values_retain_the_rejected_weight_and_original_text() -> TestResult {
    let (_directory, archive) =
        common::open(&fixture::database(TestType::String), DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let all = CatalogRecordSelection::All;
    parsed.with_faction_identities(all, None, |checked| -> TestResult {
        let [first, _] = checked.rows.as_slice() else {
            return Err("both physical identities".into());
        };
        assert_eq!(
            checked.coverage.incomplete_fields,
            [super::physical_index(first)?],
            "only the malformed owner"
        );
        check_rejected_weight(first)?;
        compare(&parsed, all, &checked)
    })?
}

fn check_rejected_weight(row: &FactionIdentityDefinition<'_>) -> TestResult {
    let weights = row
        .encounter_preset_weights()
        .value()
        .ok_or("preset weights")?;
    let preset = weights
        .first()
        .ok_or("first weight slot")?
        .value()
        .ok_or("first preset")?;
    assert_eq!(
        preset.weight().state(),
        SourceValueState::Invalid,
        "wrong weight type"
    );
    let fields = preset.authored_fields();
    let [field] = fields.roots() else {
        return Err("one rejected field".into());
    };
    assert_eq!(
        field.name().value(),
        Some(&"weight"),
        "rejected declaration"
    );
    let node = fields.value(field.value()).ok_or("original weight value")?;
    let Some(SourcePayload::String { value }) = node.value().value() else {
        return Err("original string in the weight slot".into());
    };
    assert_eq!(
        value.as_str(),
        "Fixture invalid weight",
        "original authored text"
    );
    Ok(())
}

#[test]
fn cancelled_identity_values_skip_the_callback() -> TestResult {
    let (_directory, archive) =
        common::open(&fixture::database(TestType::Single), DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    session.with_localized_queries(None, |parsed| -> TestResult {
        let cancel = CancelToken::new();
        cancel.cancel();
        let mut called = false;
        let result = parsed.values_only().with_faction_identities(
            CatalogRecordSelection::All,
            Some(&cancel),
            |_| called = true,
        );
        assert!(
            matches!(result, Err(CatalogError::Cancelled)),
            "pre-cancelled read"
        );
        assert!(!called, "no identities may be delivered after cancellation");
        Ok(())
    })
}
