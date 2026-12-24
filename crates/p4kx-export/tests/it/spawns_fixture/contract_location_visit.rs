// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::contract_locations::{
    self, ContractLocationBatch, ContractLocationSelection, ContractLocationSnapshot,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, DatasetAvailability, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, CancelToken, DataForgeEntry};
use p4kx_testkit::DataForgeBuilder;
use serde_json::Value;

use super::super::{generator_query, structures, tag_records, template};
use super::TestResult;

fn evidence(row: &ContractLocationSnapshot<'_>) -> TestResult<Value> {
    let occurrences: Vec<_> = row
        .occurrences
        .iter()
        .map(|item| {
            let origin = item.query_guid.origin();
            (
                item.value_ordinal,
                &item.query_guid,
                origin.contains_encrypted_source(),
                origin.source_set_complete(),
            )
        })
        .collect();
    let failures: Vec<_> = row
        .failures
        .iter()
        .map(|f| (f.record().index(), f.reason()))
        .collect();
    Ok(serde_json::to_value((
        row.record_index,
        row.owner_guid.map(|guid| guid.get().to_string()),
        row.availability,
        &row.rows,
        occurrences,
        &row.coverage,
        failures,
        row.tag_ancestry_surveyed,
        row.source_inventory.source_count(),
        row.source_inventory.use_count(),
    ))?)
}

#[test]
fn all_visits_preserve_physical_order_and_scope_tag_failures() -> TestResult {
    let (forge, first) = malformed_database()?;
    let (_folder, archive) = super::open(&forge)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let mut indices = Vec::new();
    let summary = contract_locations::visit_contract_location_queries(
        &archive,
        ContractLocationBatch::All,
        None,
        |row| -> TestResult {
            indices.push(row.record_index);
            let direct = parsed.with_contract_location_queries(
                ContractLocationSelection::owner(row.record_index),
                None,
                |result| evidence(&result),
            )??;
            assert_eq!(
                evidence(row)?,
                direct,
                "each owner must match its isolated read"
            );
            check_survey(row, [first, first + 3]);
            Ok(())
        },
    )?;
    assert_eq!(
        indices,
        [first, first + 1, first + 2, first + 3],
        "keep duplicate GUIDs, development and service beacon Templates, excluding Tag Records"
    );
    assert_eq!(summary.owner_count, indices.len(), "count physical owners");
    assert_eq!(
        summary.tag_demand_count, 2,
        "count requesting owners even on a cache hit"
    );
    Ok(())
}

#[test]
fn catalog_templates_keep_occurrences_and_exclude_other_owners() -> TestResult {
    let (forge, index) = super::repeated_locations_and_empty_broker()?;
    let forge = forge
        .record(generator_query::generator())
        .record(template::leftover());
    let (_folder, archive) = super::open(&forge)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let summary = parsed.visit_contract_location_queries(
        ContractLocationBatch::CatalogTemplates,
        None,
        |row| -> TestResult {
            assert_eq!(row.record_index, index, "only the admitted Template");
            let direct = parsed.with_contract_location_queries(
                ContractLocationSelection::owner(index),
                None,
                |snapshot| evidence(&snapshot),
            )??;
            assert_eq!(evidence(row)?, direct, "preserve each source occurrence");
            Ok(())
        },
    )?;
    assert_eq!(summary.owner_count, 1, "one admitted Template");
    assert_eq!(summary.row_count, 1, "one content GUID");
    assert_eq!(summary.occurrence_count, 2, "both location properties");
    Ok(())
}

pub(super) fn malformed_database() -> TestResult<(DataForgeBuilder, u32)> {
    let tags = tag_records();
    let first = u32::try_from(tags.len())?;
    let [database, remaining @ ..] = tags;
    let builder = structures::structures(DataForgeBuilder::new().version(8));
    let forge = std::iter::once(database.with_instance_index(u16::MAX))
        .chain(remaining)
        .chain([
            generator_query::generator(),
            template::leftover(),
            template::elsewhere(),
            generator_query::generator(),
        ])
        .fold(builder, DataForgeBuilder::record);
    Ok((forge, first))
}

fn check_survey(row: &ContractLocationSnapshot<'_>, generators: [u32; 2]) {
    if generators.contains(&row.record_index) {
        assert!(
            row.tag_ancestry_surveyed,
            "Generator {} needs tag ancestry, got {} rows and coverage {:?}",
            row.record_index,
            row.rows.len(),
            row.coverage
        );
        assert!(
            row.failures.iter().any(|f| f.record().index() == 0),
            "the failed database belongs to each requester"
        );
        assert!(
            row.coverage.incomplete_fields.is_empty(),
            "survey failures stay separate from local failures"
        );
    } else {
        assert!(
            !row.tag_ancestry_surveyed && row.failures.is_empty(),
            "empty Templates inherit no survey"
        );
    }
}

#[test]
fn selected_visits_keep_content_filters_missing_owners_and_repeated_requests() -> TestResult {
    let (forge, index) = super::repeated_locations_and_empty_broker()?;
    let (_folder, archive) = super::open(&forge)?;
    let entry = DataForgeEntry::read(&archive)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    let requests = selection_cases(&parsed, index)?;
    let mut expected = requests.into_iter();
    let summary = contract_locations::visit_contract_location_queries_from(
        &archive,
        &entry,
        ContractLocationBatch::Selected(&requests),
        None,
        |row| -> TestResult {
            let selection = expected.next().ok_or("unexpected extra callback")?;
            let direct = parsed
                .with_contract_location_queries(selection, None, |result| evidence(&result))??;
            assert_eq!(
                evidence(row)?,
                direct,
                "selected snapshot must match its direct query"
            );
            Ok(())
        },
    )?;
    assert_eq!(
        summary.owner_count,
        requests.len(),
        "one callback per request"
    );
    assert_eq!(
        summary.row_count, 2,
        "one pooled row for each matching filter"
    );
    assert_eq!(
        summary.occurrence_count, 4,
        "both original slots for each matching filter"
    );
    Ok(())
}

#[test]
fn empty_visit_retains_source_availability() -> TestResult {
    let (forge, _) = super::repeated_locations_and_empty_broker()?;
    let (_folder, archive) = super::open(&forge)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let empty = session.visit_contract_location_queries::<CatalogError>(
        ContractLocationBatch::Selected(&[]),
        None,
        |_| Err(CatalogError::Cancelled),
    )?;
    assert_eq!(
        empty.owner_count, 0,
        "an empty request supplies no callbacks"
    );
    assert!(
        matches!(empty.availability, DatasetAvailability::Available),
        "an empty request retains declaration availability"
    );
    Ok(())
}

#[test]
fn callback_failure_and_cancellation_stop_before_the_next_owner() -> TestResult {
    let (forge, _) = super::repeated_locations_and_empty_broker()?;
    let (_folder, archive) = super::open(&forge)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let mut count = 0;
    let failed = parsed.visit_contract_location_queries::<Box<dyn Error>>(
        ContractLocationBatch::All,
        None,
        |_| {
            count += 1;
            Err("consumer stopped".into())
        },
    );
    assert_eq!(
        failed.err().ok_or("missing callback error")?.to_string(),
        "consumer stopped",
        "preserve callback errors"
    );
    assert_eq!(count, 1, "do not resume after callback failure");
    let cancel = CancelToken::new();
    let result = parsed.visit_contract_location_queries::<CatalogError>(
        ContractLocationBatch::All,
        Some(&cancel),
        |_| {
            count += 1;
            cancel.cancel();
            Ok(())
        },
    );
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "cancel even after a successful callback"
    );
    assert_eq!(count, 2, "no subsequent callbacks after cancellation");
    Ok(())
}

#[test]
fn replacing_the_build_during_a_visit_invalidates_the_session() -> TestResult {
    check_changed_build(false)
}

#[test]
fn restoring_a_change_seen_by_the_session_cannot_resume_callbacks() -> TestResult {
    check_changed_build(true)
}

fn check_changed_build(restore_after_detection: bool) -> TestResult {
    let (forge, _) = super::repeated_locations_and_empty_broker()?;
    let (folder, initial) = super::open(&forge)?;
    drop(initial);
    p4kx_testkit::write_build_manifest(folder.path(), "test-main", "5.0.0", "12345", "fixture")?;
    let archive = Archive::open_with_key(
        folder.path().join("Data.p4k"),
        Some(p4kx_testkit::test_key()),
    )?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let mut count = 0;
    let result = session.visit_contract_location_queries(
        ContractLocationBatch::All,
        None,
        |_| -> TestResult {
            count += 1;
            p4kx_testkit::write_build_manifest(
                folder.path(),
                "test-main",
                "5.0.0",
                "12346",
                "fixture",
            )?;
            if restore_after_detection {
                assert!(
                    matches!(session.parsed(None), Err(CatalogError::ArchiveChanged(_))),
                    "a nested read must observe the changed Build"
                );
                p4kx_testkit::write_build_manifest(
                    folder.path(),
                    "test-main",
                    "5.0.0",
                    "12345",
                    "fixture",
                )?;
            }
            Ok(())
        },
    );
    let error = result.err().ok_or("missing Archive change error")?;
    assert!(
        matches!(
            error.downcast_ref::<CatalogError>(),
            Some(CatalogError::ArchiveChanged(_))
        ),
        "a changed Build cannot produce a successful summary"
    );
    assert_eq!(count, 1, "no callbacks may follow the Build change");
    assert!(
        matches!(session.parsed(None), Err(CatalogError::ArchiveChanged(_))),
        "the original session stays invalid"
    );
    Ok(())
}

pub(super) fn check_partial(
    archive: &Archive,
    parsed: &ParsedCatalogQueries<'_>,
    owner: u32,
) -> TestResult {
    let requests = [
        ContractLocationSelection::owner(owner),
        ContractLocationSelection::content(owner, p4kx_extraction::Guid::default()),
    ];
    let summary = contract_locations::visit_contract_location_queries(
        archive,
        ContractLocationBatch::Selected(&requests),
        None,
        |row| -> TestResult {
            assert_eq!(
                row.coverage.incomplete_fields,
                [owner],
                "a filter must preserve local failures"
            );
            assert_eq!(row.failures.len(), 1, "one malformed property per visit");
            Ok(())
        },
    )?;
    assert_eq!(
        summary.row_count, 1,
        "only the unfiltered owner contributes content"
    );
    assert_eq!(
        summary.occurrence_count, 2,
        "the two intact properties remain visible"
    );
    super::values::compare_selected(parsed, &requests)
}

pub(super) fn selection_cases(
    parsed: &ParsedCatalogQueries<'_>,
    index: u32,
) -> TestResult<[ContractLocationSelection; 5]> {
    let owner = ContractLocationSelection::owner(index);
    let guid = parsed
        .with_contract_location_queries(owner, None, |row| {
            row.rows.first().map(|query| query.guid.get())
        })?
        .ok_or("expected a location")?;
    let filtered = ContractLocationSelection::content(index, guid);
    let requests = [
        ContractLocationSelection::owner(index + 1),
        filtered,
        ContractLocationSelection::owner(u32::MAX),
        ContractLocationSelection::content(index, p4kx_extraction::Guid::default()),
        filtered,
    ];
    Ok(requests)
}
