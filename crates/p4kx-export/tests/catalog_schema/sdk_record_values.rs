// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogQuerySession, CatalogRecordCoverage, DatasetAvailability, RecordValues, ReputationRows,
    ReputationSelection, ReputationSnapshot, ReputationValueRows, ReputationValues, ValueSelection,
};
use p4kx_extraction::EvidenceStatus;
use serde::Serialize;

use super::TestResult;

use crate::sdk_marker_values as markers;

pub(super) fn check_selection(checked: &CatalogRecordCoverage, values: &ValueSelection) {
    assert_eq!(
        values.unreadable_headers, checked.unreadable_headers,
        "headers"
    );
    assert_eq!(
        values.unreadable_bodies, checked.unreadable_bodies,
        "bodies"
    );
    assert_eq!(
        values.skipped_leftovers, checked.skipped_leftovers,
        "leftovers"
    );
}

pub(super) fn check_availability(
    checked: DatasetAvailability,
    values: DatasetAvailability,
) -> TestResult {
    assert_eq!(
        serde_json::to_value(values)?,
        serde_json::to_value(checked)?,
        "availability"
    );
    Ok(())
}

pub(super) fn records(
    rows: &[impl Serialize],
    availability: DatasetAvailability,
    coverage: &CatalogRecordCoverage,
    values: &RecordValues<'_, impl Serialize>,
) -> TestResult {
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "unassessed query"
    );
    assert!(values.requested_languages.is_empty(), "no locale requested");
    assert!(values.available_languages.is_empty(), "no locale read");
    check_selection(coverage, &values.selection);
    check_availability(availability, values.availability)?;
    markers::check(rows, &values.rows)
}

fn family(
    checked: Option<&ReputationRows<impl Serialize>>,
    values: Option<&ReputationValueRows<impl Serialize>>,
) -> TestResult {
    match (checked, values) {
        (None, None) => Ok(()),
        (Some(checked), Some(values)) => {
            assert!(
                matches!(values.evidence, EvidenceStatus::Unassessed),
                "unassessed family"
            );
            check_selection(&checked.coverage, &values.selection);
            check_availability(checked.availability, values.availability)?;
            markers::check(&checked.rows, &values.rows)
        }
        _ => Err("reputation family selection changed".into()),
    }
}

pub(super) fn reputation(
    session: &CatalogQuerySession<'_>,
    selection: ReputationSelection,
    checked: &ReputationSnapshot<'_>,
) -> TestResult {
    session
        .parsed(None)?
        .values_only()
        .with_reputation(selection, None, |values| {
            assert!(
                matches!(values.evidence, EvidenceStatus::Unassessed),
                "unassessed query"
            );
            assert_eq!(values.build, checked.build, "Archive build");
            assert_eq!(
                values.requested_languages, checked.requested_languages,
                "requested locales"
            );
            assert_eq!(
                values.available_languages, checked.available_languages,
                "available locales"
            );
            assert_eq!(
                values.localization_notes, checked.localization_notes,
                "localization notes"
            );
            markers::check(&checked.public_names, &values.public_names)?;
            markers::check(&checked.game_texts, &values.game_texts)?;
            family(
                checked.faction_reputations.as_ref(),
                values.faction_reputations.as_ref(),
            )?;
            family(checked.scopes.as_ref(), values.scopes.as_ref())?;
            family(checked.standings.as_ref(), values.standings.as_ref())?;
            family(checked.contexts.as_ref(), values.contexts.as_ref())?;
            family(checked.perks.as_ref(), values.perks.as_ref())?;
            family(
                checked.trigger_records.as_ref(),
                values.trigger_records.as_ref(),
            )?;
            check_standings(&values)
        })?
}

fn check_standings(values: &ReputationValues<'_>) -> TestResult {
    let Some(scopes) = &values.scopes else {
        return Ok(());
    };
    let [scope] = scopes.rows.as_slice() else {
        return Err("one scope".into());
    };
    let links = scope
        .standings()
        .and_then(|row| row.value())
        .ok_or("standing map")?;
    assert!(!links.is_empty(), "positive standing links");
    for slot in links {
        let link = slot.value().ok_or("standing link")?;
        let row = values.standing(link).ok_or("physical standing")?;
        assert_eq!(
            row.source().record_index().value(),
            link.target_record_index().value(),
            "physical index"
        );
        assert_eq!(
            row.source().guid().value(),
            link.guid().value(),
            "standing GUID"
        );
    }
    Ok(())
}
