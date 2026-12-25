// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::contract_locations::{
    ContractLocationBatch, ContractLocationSelection, ContractLocationSnapshot,
    ContractLocationValues,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, ParsedCatalogQueries,
};
use p4kx_extraction::{CancelToken, EvidenceMode, EvidenceStatus};

use super::super::{generator_query, template};
use super::{TestResult, visit};

fn compare(
    checked: &ContractLocationSnapshot<'_>,
    values: &ContractLocationValues<'_>,
) -> TestResult {
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "no field assessment for owner {}",
        values.record_index
    );
    assert_eq!(values.build, checked.build, "same Archive Build");
    assert_eq!(values.record_index, checked.record_index, "physical index");
    assert_eq!(values.owner_guid, checked.owner_guid, "owner admission");
    assert_eq!(
        serde_json::to_value(values.availability)?,
        serde_json::to_value(checked.availability)?,
        "schema availability"
    );
    assert_eq!(
        serde_json::to_value(&values.rows)?,
        serde_json::to_value(&checked.rows)?,
        "normalized operands and content order"
    );
    assert_eq!(
        values.tag_ancestry_surveyed, checked.tag_ancestry_surveyed,
        "owner-local tag demand"
    );
    assert_eq!(
        values.failures, checked.failures,
        "property and survey errors"
    );
    assert!(
        values
            .failures
            .iter()
            .map(|error| error.record().index())
            .eq(checked.failures.iter().map(|error| error.record().index())),
        "each failure still identifies its physical Record"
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
        "admission"
    );
    compare_occurrences(checked, values);
    Ok(())
}

fn compare_occurrences(
    checked: &ContractLocationSnapshot<'_>,
    values: &ContractLocationValues<'_>,
) {
    assert_eq!(
        values.occurrences.len(),
        checked.occurrences.len(),
        "retain aliases"
    );
    let pairs = values.occurrences.iter().zip(&checked.occurrences);
    for (plain, marked) in pairs {
        assert_eq!(
            plain.value_ordinal, marked.value_ordinal,
            "declaration order"
        );
        assert_eq!(
            Some(&plain.query_guid),
            marked.query_guid.value(),
            "content key"
        );
        assert_eq!(
            marked.query_guid.origin().evidence_mode(),
            EvidenceMode::Checked,
            "a checked read on this session must still assess each key"
        );
    }
}

pub(super) fn compare_selected(
    parsed: &ParsedCatalogQueries<'_>,
    requests: &[ContractLocationSelection],
) -> TestResult {
    let mut expected = requests.iter();
    let summary = parsed.values_only().visit_contract_location_queries(
        ContractLocationBatch::Selected(requests),
        None,
        |row| -> TestResult {
            let selection = *expected.next().ok_or("unexpected owner")?;
            parsed.with_contract_location_queries(selection, None, |checked| -> TestResult {
                compare(&checked, row)?;
                parsed
                    .values_only()
                    .with_contract_location_queries(selection, None, |single| {
                        compare(&checked, &single)
                    })?
            })?
        },
    )?;
    assert_eq!(
        summary.counts.owner_count,
        requests.len(),
        "callback per requested owner"
    );
    assert!(
        matches!(summary.evidence, EvidenceStatus::Unassessed),
        "the summary identifies the opt-in even for an empty batch"
    );
    assert!(expected.next().is_none(), "preserve all requests");
    Ok(())
}

#[test]
fn location_values_preserve_content_filters_missing_owners_and_repeated_occurrences() -> TestResult
{
    let (forge, index) = super::repeated_locations_and_empty_broker()?;
    let (_folder, archive) = super::open(&forge)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    compare_selected(&parsed, &[])?;
    compare_selected(&parsed, &visit::selection_cases(&parsed, index)?)
}

#[test]
fn template_location_values_retain_aliases_and_exclude_leftovers_and_other_families() -> TestResult
{
    let (forge, index) = super::repeated_locations_and_empty_broker()?;
    let forge = forge
        .record(generator_query::generator())
        .record(template::leftover());
    let (_folder, archive) = super::open(&forge)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let summary = parsed.values_only().visit_contract_location_queries(
        ContractLocationBatch::CatalogTemplates,
        None,
        |row| -> TestResult {
            assert_eq!(row.record_index, index, "only catalog-admitted templates");
            parsed.with_contract_location_queries(
                ContractLocationSelection::owner(index),
                None,
                |checked| compare(&checked, row),
            )?
        },
    )?;
    assert_eq!(summary.counts.owner_count, 1, "one admitted template");
    assert_eq!(summary.counts.row_count, 1, "one normalized query");
    assert_eq!(
        summary.counts.occurrence_count, 2,
        "both physical declarations"
    );
    Ok(())
}

#[test]
fn location_values_share_tag_lookup_and_isolate_survey_errors_to_requesters() -> TestResult {
    let (forge, first) = visit::malformed_database()?;
    let (_folder, archive) = super::open(&forge)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let mut indices = Vec::new();
    let summary = parsed.values_only().visit_contract_location_queries(
        ContractLocationBatch::All,
        None,
        |row| -> TestResult {
            indices.push(row.record_index);
            parsed.with_contract_location_queries(
                ContractLocationSelection::owner(row.record_index),
                None,
                |checked| compare(&checked, row),
            )?
        },
    )?;
    assert_eq!(
        indices,
        [first, first + 1, first + 2, first + 3],
        "physical order"
    );
    assert_eq!(summary.counts.tag_demand_count, 2, "both tag consumers");
    Ok(())
}

#[test]
fn location_values_stop_on_consumer_error_or_cancellation() -> TestResult {
    let (forge, index) = super::repeated_locations_and_empty_broker()?;
    let (_folder, archive) = super::open(&forge)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let mut count = 0;
    let failed = values.visit_contract_location_queries::<Box<dyn Error>>(
        ContractLocationBatch::All,
        None,
        |_| {
            count += 1;
            Err("stop".into())
        },
    );
    assert_eq!(
        failed.err().ok_or("visitor error missing")?.to_string(),
        "stop",
        "preserve error"
    );
    assert_eq!(count, 1, "no additional callbacks after visitor failure");
    let cancel = CancelToken::new();
    let stopped = values.visit_contract_location_queries::<CatalogError>(
        ContractLocationBatch::All,
        Some(&cancel),
        |_| {
            count += 1;
            cancel.cancel();
            Ok(())
        },
    );
    assert!(
        matches!(stopped, Err(CatalogError::Cancelled)),
        "stop after callback"
    );
    let cancelled = values.with_contract_location_queries(
        ContractLocationSelection::owner(index),
        Some(&cancel),
        |_| count += 1,
    );
    assert!(
        matches!(cancelled, Err(CatalogError::Cancelled)),
        "stop before read"
    );
    assert_eq!(count, 2, "no extra callbacks on cancellation");
    Ok(())
}
