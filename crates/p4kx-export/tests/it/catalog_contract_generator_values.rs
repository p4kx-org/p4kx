// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
    ContractGeneratorSnapshot, ContractGeneratorValues, ParsedCatalogQueries,
};
use p4kx_export::{CatalogError, ExportDiagnosticCode};
use p4kx_extraction::{CancelToken, EvidenceMode, EvidenceStatus, SourceValueState};
use p4kx_testkit::{DataForgeBuilder, TestRecord, TestStruct};

use super::{TestResult, projection_notes, scope};
use crate::commodity_v3_fixture::{self as fixture, DcbOrigin};
use crate::sdk_marker_values;

#[test]
fn raw_values_keep_physical_duplicates_and_skip_unrelated_payloads() -> TestResult {
    let (_folder, archive) = scope::locked_archive()?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    for selection in [
        CatalogRecordSelection::Guid(fixture::guid(scope::OWNER).parse()?),
        CatalogRecordSelection::RecordIndex(5),
        CatalogRecordSelection::RecordIndex(u32::MAX),
    ] {
        compare(&parsed, selection)?;
    }
    assert_eq!(
        archive.key_demand().snapshot().unread(),
        0,
        "locked locale stays unopened"
    );
    Ok(())
}

#[test]
fn both_views_report_unreadable_generator_bodies() -> TestResult {
    const GENERATOR: &str = "ContractGenerator";
    let record = TestRecord::new(
        scope::OWNER,
        GENERATOR,
        "ContractGenerator.Unreadable",
        format!("{}unreadable.xml", scope::PREFIX),
    )
    .with_instance_index(u16::MAX);
    let source = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new(GENERATOR))
        .record(record);
    let (_folder, archive) = fixture::open(&source, DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let view = parsed.values_only();
    let all = CatalogRecordSelection::All;
    compare(&parsed, all)?;
    view.with_contract_generators(all, None, |values| {
        assert!(values.rows.is_empty(), "failed owner is absent");
        assert_eq!(
            values.selection.unreadable_bodies,
            [0],
            "definition failure"
        );
    })?;
    view.with_contract_generator_facets(all, None, |values| {
        assert!(
            values.local_generators.is_empty() && values.scenario_requirements.is_empty(),
            "no facets for failed owner"
        );
        assert_eq!(values.selection.unreadable_bodies, [0], "facet failure");
    })?;
    Ok(())
}

#[test]
fn raw_values_keep_failed_interpretations_and_unreadable_data() -> TestResult {
    for source in [
        projection_notes::interpretation_failure_database(),
        scope::coverage_database(),
    ] {
        let (_folder, archive) = fixture::open(&source, DcbOrigin::Encrypted)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        compare(&session.parsed(None)?, CatalogRecordSelection::All)?;
    }
    Ok(())
}

#[test]
fn malformed_completion_flag_keeps_the_public_diagnostic_and_raw_error() -> TestResult {
    let source = projection_notes::malformed_result_database();
    let (_folder, archive) = fixture::open(&source, DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let all = CatalogRecordSelection::All;
    compare(&parsed, all)?;
    parsed
        .values_only()
        .with_contract_generators(all, None, |values| -> TestResult {
            let [note] = values.projection_notes.as_slice() else {
                return Err("one invalid completion flag".into());
            };
            assert_eq!(note.record_index(), 0, "physical Generator owner");
            assert_eq!(
                note.code(),
                ExportDiagnosticCode::UnreadableSource,
                "decoder failure"
            );
            assert_eq!(
                note.field(),
                "contractResults.splitPointsForParty",
                "nested field path"
            );
            assert_eq!(
                note.source_type(),
                Some("ContractResult_CompletionTags"),
                "declaring type"
            );
            assert!(
                note.blocks_projection(),
                "unreadable field blocks interpretation"
            );
            let row = values.rows.first().ok_or("physical Generator")?;
            let result = row.completion_tag_results().first().ok_or("typed result")?;
            assert_eq!(
                result.split_points_for_party().state(),
                SourceValueState::Unreadable,
                "typed read state"
            );
            assert!(
                row.source()
                    .values()
                    .iter()
                    .any(|node| node.original_error().is_some()),
                "raw decoder failure"
            );
            Ok(())
        })?
}

fn compare(parsed: &ParsedCatalogQueries<'_>, selection: CatalogRecordSelection) -> TestResult {
    parsed.with_contract_generators(selection, None, |checked| -> TestResult {
        parsed
            .values_only()
            .with_contract_generators(selection, None, |values| -> TestResult {
                assert!(
                    matches!(values.evidence, EvidenceStatus::Unassessed),
                    "explicit opt-in"
                );
                assert_eq!(
                    values.requested_languages, checked.requested_languages,
                    "locale policy"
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
                    serde_json::to_value(values.availability)?,
                    serde_json::to_value(checked.availability)?,
                    "schema presence"
                );
                sdk_marker_values::check(&checked.rows, &values.rows)?;
                check_diagnostics(&checked, &values);
                Ok(())
            })?
    })?
}

fn check_diagnostics(
    checked: &ContractGeneratorSnapshot<'_>,
    values: &ContractGeneratorValues<'_>,
) {
    assert_eq!(
        values.projection_notes.len(),
        checked.projection_notes.len(),
        "typed field notes"
    );
    let notes = values
        .projection_notes
        .iter()
        .zip(&checked.projection_notes);
    for (actual, expected) in notes {
        assert_eq!(actual.record_index(), expected.record_index(), "note owner");
        assert_eq!(actual.code(), expected.code(), "note category");
        assert_eq!(actual.field(), expected.field(), "note field");
        assert_eq!(
            actual.source_type(),
            expected.source_type(),
            "declaring type"
        );
        assert_eq!(
            actual.error().to_string(),
            expected.error().to_string(),
            "typed field error"
        );
    }
    assert_eq!(
        values.projection_failures.len(),
        checked.projection_failures.len(),
        "failed interpretations"
    );
    let failures = values
        .projection_failures
        .iter()
        .zip(&checked.projection_failures);
    for (actual, expected) in failures {
        assert_eq!(
            actual.record_index(),
            expected.record_index(),
            "failure owner"
        );
        assert_eq!(
            actual.error().to_string(),
            expected.error().to_string(),
            "mission-item error"
        );
    }
}

#[test]
fn cancellation_during_raw_values_preserves_checked_generator_reads() -> TestResult {
    let (_folder, archive) = fixture::open(&scope::scope_database(), DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let owner = CatalogRecordSelection::RecordIndex(0);
    let cancel = CancelToken::new();
    let outcome = parsed
        .values_only()
        .with_contract_generators(owner, Some(&cancel), |_| cancel.cancel());
    assert!(
        matches!(outcome, Err(CatalogError::Cancelled)),
        "outer cancellation"
    );
    parsed.with_contract_generators(owner, None, |snapshot| -> TestResult {
        let row = snapshot.rows.first().ok_or("checked Generator")?;
        assert_eq!(
            row.header().guid().origin().evidence_mode(),
            EvidenceMode::Checked,
            "per-call mode"
        );
        Ok(())
    })?
}
