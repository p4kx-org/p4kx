// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
    ContractGeneratorFacetSnapshot, ContractGeneratorFacetValues,
};
use p4kx_extraction::{CancelToken, EvidenceMode, EvidenceStatus};
use serde_json::json;

use super::{TestResult, fixture};
use crate::sdk_marker_values;

#[test]
fn generator_facet_values_keep_original_slots_and_selected_owner_references() -> TestResult<()> {
    for input in [
        fixture::Input::Encrypted,
        fixture::Input::LockedLocale,
        fixture::Input::DanglingScenario,
        fixture::Input::MalformedCoverage,
    ] {
        let (_folder, archive) = fixture::open(input)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
        let parsed = session.parsed(None)?;
        for selection in [
            CatalogRecordSelection::All,
            CatalogRecordSelection::RecordIndex(fixture::PRIMARY_INDEX),
            CatalogRecordSelection::RecordIndex(u32::MAX),
        ] {
            parsed.with_contract_generator_facets(
                selection,
                None,
                |checked| -> TestResult<()> {
                    parsed.values_only().with_contract_generator_facets(
                        selection,
                        None,
                        |values| compare(&checked, &values),
                    )?
                },
            )??;
        }
    }
    Ok(())
}

fn compare(
    checked: &ContractGeneratorFacetSnapshot<'_>,
    values: &ContractGeneratorFacetValues<'_>,
) -> TestResult<()> {
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "explicit opt-in"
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
        json!([
            values.local_generator_availability,
            values.scenario_requirement_availability
        ]),
        json!([
            checked.local_generator_availability,
            checked.scenario_requirement_availability
        ]),
        "schema availability"
    );
    sdk_marker_values::check(&checked.local_generators, &values.local_generators)?;
    sdk_marker_values::check(
        &checked.scenario_requirements,
        &values.scenario_requirements,
    )?;
    for row in &values.local_generators {
        assert_eq!(
            row.handler_index_origin().evidence_mode(),
            EvidenceMode::ValuesOnly,
            "physical handler source"
        );
    }
    Ok(())
}

#[test]
fn cancelled_generator_facets_do_not_call_the_values_consumer() -> TestResult<()> {
    let (_folder, archive) = fixture::open(fixture::Input::LockedLocale)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let cancel = CancelToken::new();
    cancel.cancel();
    let mut called = false;
    let result = parsed.values_only().with_contract_generator_facets(
        CatalogRecordSelection::All,
        Some(&cancel),
        |_| called = true,
    );
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "pre-cancelled call"
    );
    assert!(!called, "no consumer side effects");
    Ok(())
}
