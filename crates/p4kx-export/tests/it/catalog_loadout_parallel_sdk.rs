// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::num::NonZeroUsize;
use std::thread;

use p4kx_export::CatalogError;
#[cfg(feature = "verification")]
use p4kx_export::catalog_queries::ParsedCatalogQueries;
use p4kx_export::catalog_queries::equipment::{
    LoadoutOwnerSelection, LoadoutOwnerSnapshot, LoadoutVisitSummary,
    visit_loadout_owners_parallel_from,
};
use p4kx_export::catalog_queries::{CatalogQuerySession, CatalogRecordSelection};
use p4kx_extraction::{CancelToken, DataForgeEntry};

use super::{NO_LANGUAGES, Stop, TestResult, assert_marker_inventory, fixture};

const ALL: LoadoutOwnerSelection<'static> =
    LoadoutOwnerSelection::Records(CatalogRecordSelection::All);

#[test]
fn empty_and_conflicting_selections_preserve_aliases_and_coverage() -> TestResult {
    use rayon::ThreadPoolBuilder;
    for workers in [1, 2] {
        let pool = ThreadPoolBuilder::new().num_threads(workers).build()?;
        pool.install(|| compare_aliases().map_err(|error| error.to_string()))?;
    }
    Ok(())
}

fn compare_aliases() -> TestResult {
    let (_folder, archive, guid) = super::shared::shared_guid_fixture()?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let selections = [
        (LoadoutOwnerSelection::RecordIndices(&[]), 0),
        (
            LoadoutOwnerSelection::RecordIndices(&[2, 0, 2, u32::MAX]),
            2,
        ),
        (
            LoadoutOwnerSelection::Records(CatalogRecordSelection::Guid(guid)),
            2,
        ),
    ];
    for (selection, count) in selections {
        let mut ordered = Vec::new();
        let expected = parsed.visit_loadout_owners(selection, None, |owner| -> TestResult {
            ordered.push(snapshot(owner)?);
            Ok(())
        })?;
        assert_eq!(ordered.len(), count, "distinct physical aliases");
        let mut rows = ordered.iter();
        let actual = parsed.visit_loadout_owners_parallel(
            selection,
            NonZeroUsize::new(2).ok_or("two aliases")?,
            None,
            |owner| -> TestResult {
                assert_marker_inventory(&owner.source_inventory);
                assert_eq!(
                    &snapshot(owner)?,
                    rows.next().ok_or("extra owner")?,
                    "physical order, row and dependencies"
                );
                Ok(())
            },
        )?;
        assert!(rows.next().is_none(), "complete selection");
        compare_summaries(&actual, &expected)?;
    }
    Ok(())
}

#[test]
fn parallel_windows_preserve_every_owner_and_terminal_coverage() -> TestResult {
    for workers in [1, 2] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()?;
        pool.install(|| compare_windows().map_err(|error| error.to_string()))?;
    }
    Ok(())
}

fn compare_windows() -> TestResult {
    let (_folder, archive) = fixture()?;
    let entry = DataForgeEntry::read(&archive)?;
    let session = CatalogQuerySession::from_entry(&archive, &entry, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let caller = thread::current().id();
    let mut ordered = Vec::new();
    let mut incomplete_owners = 0;
    let expected = parsed.visit_loadout_owners(ALL, None, |owner| -> TestResult {
        assert_marker_inventory(&owner.source_inventory);
        incomplete_owners += usize::from(!owner.dependencies.is_complete());
        ordered.push(snapshot(owner)?);
        Ok(())
    })?;
    assert!(ordered.len() > 2, "multiple windows exercise cache reuse");
    assert!(
        incomplete_owners > 0,
        "the fixture includes an incomplete owner"
    );
    assert_eq!(
        expected.owners_with_incomplete_dependencies, incomplete_owners,
        "serial count matches individual dependency reports"
    );
    #[cfg(feature = "verification")]
    compare_profiled(&parsed, &ordered, &expected)?;
    for size in [1, 2, usize::MAX] {
        let mut rows = ordered.iter();
        let actual = visit_loadout_owners_parallel_from(
            &archive,
            &entry,
            ALL,
            NonZeroUsize::new(size).ok_or("window")?,
            None,
            |owner| -> TestResult {
                assert_eq!(thread::current().id(), caller, "callback stays on caller");
                assert_marker_inventory(&owner.source_inventory);
                assert_eq!(
                    &snapshot(owner)?,
                    rows.next().ok_or("extra owner")?,
                    "ordered values, markers and dependencies"
                );
                Ok(())
            },
        )?;
        assert!(rows.next().is_none(), "every admitted owner is delivered");
        compare_summaries(&actual, &expected)?;
        let mut surveyed = ordered.iter();
        let summary = parsed.visit_loadout_owners_with_parallel_survey(
            ALL,
            NonZeroUsize::new(size).ok_or("window")?,
            None,
            |owner| -> TestResult {
                assert_eq!(thread::current().id(), caller);
                assert_marker_inventory(&owner.source_inventory);
                assert_eq!(&snapshot(owner)?, surveyed.next().ok_or("extra owner")?);
                Ok(())
            },
        )?;
        assert!(
            surveyed.next().is_none(),
            "survey delivers every admitted owner"
        );
        compare_summaries(&summary, &expected)?;
    }
    Ok(())
}

#[cfg(feature = "verification")]
fn compare_profiled(
    parsed: &ParsedCatalogQueries<'_>,
    ordered: &[Observed],
    expected: &LoadoutVisitSummary,
) -> TestResult {
    use p4kx_export::catalog_queries::equipment::SeedMode;

    for mode in [SeedMode::Enabled, SeedMode::Disabled] {
        let mut rows = ordered.iter();
        let mut measured = 0;
        let mut seeds = 0;
        let actual = parsed.profile_loadout_windows(
            ALL,
            mode,
            None,
            |owner| -> TestResult {
                assert_marker_inventory(&owner.source_inventory);
                assert_eq!(
                    &snapshot(owner)?,
                    rows.next().ok_or("extra owner")?,
                    "profile preserves rows and dependencies"
                );
                Ok(())
            },
            |window| {
                assert!((1..=32).contains(&window.owners), "bounded window");
                measured += window.owners;
                seeds += window.reads.seeded;
            },
        )?;
        assert!(rows.next().is_none(), "all admitted owners delivered");
        assert_eq!(measured, ordered.len(), "one read timing per owner");
        assert_eq!(seeds > 0, mode == SeedMode::Enabled, "seeding control");
        compare_summaries(&actual, expected)?;
    }
    Ok(())
}

fn compare_summaries(actual: &LoadoutVisitSummary, expected: &LoadoutVisitSummary) -> TestResult {
    assert_eq!(actual.build, expected.build, "build");
    assert_eq!(
        serde_json::to_value(actual.availability)?,
        serde_json::to_value(expected.availability)?,
        "availability"
    );
    assert_eq!(actual.owner_count, expected.owner_count, "owner count");
    assert_eq!(actual.row_count, expected.row_count, "row count");
    assert_eq!(
        actual.owners_with_incomplete_dependencies, expected.owners_with_incomplete_dependencies,
        "incomplete owner count"
    );
    assert_eq!(actual.coverage, expected.coverage, "coverage");
    assert_eq!(
        actual.missing_record_indices, expected.missing_record_indices,
        "missing indices"
    );
    assert_eq!(
        actual.dependencies_complete, expected.dependencies_complete,
        "dependency completeness"
    );
    Ok(())
}

#[derive(Debug, PartialEq)]
struct Observed {
    row: serde_json::Value,
    alignment: Vec<p4kx_export::catalog_queries::equipment::AlignmentDependency>,
    failures: Vec<p4kx_export::catalog_queries::equipment::EquipmentEntryFailure>,
}

fn snapshot(owner: &LoadoutOwnerSnapshot) -> Result<Observed, Box<dyn Error>> {
    let resolver = &owner.dependencies.resolver;
    Ok(Observed {
        row: serde_json::to_value((
            owner.record_index,
            owner.entity_guid.stored(),
            owner.entity_kind,
            &owner.row,
            resolver.failed_records(),
            resolver.incomplete_records(),
            resolver.incomplete_fields(),
            resolver.directory_complete(),
        ))?,
        alignment: owner.dependencies.alignment.clone(),
        failures: resolver.failed_entries().to_vec(),
    })
}

#[test]
fn delivery_stops_even_with_pending_rows_and_local_callback_state() -> TestResult {
    let pool = rayon::ThreadPoolBuilder::new().num_threads(2).build()?;
    pool.install(|| check_stop().map_err(|error| error.to_string()))?;
    Ok(())
}

fn check_stop() -> TestResult {
    let (_folder, archive) = fixture()?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    #[cfg(feature = "verification")]
    check_profile_stop(&session)?;
    let window = NonZeroUsize::new(3).ok_or("window")?;
    let mut calls = 0;
    let failed = session.visit_loadout_owners_parallel(ALL, window, None, |_| {
        calls += 1;
        Err(Stop::Visitor)
    });
    assert!(
        matches!(failed, Err(Stop::Visitor)),
        "original visitor error"
    );
    assert_eq!(calls, 1, "no later callback after rejection");
    let token = CancelToken::new();
    let mut calls = 0;
    let cancelled = session.parsed(None)?.visit_loadout_owners_parallel::<Stop>(
        ALL,
        window,
        Some(&token),
        |_| {
            calls += 1;
            token.cancel();
            Ok(())
        },
    );
    assert!(
        matches!(cancelled, Err(Stop::Catalog(CatalogError::Cancelled))),
        "cancellation wins over queued rows"
    );
    assert_eq!(calls, 1, "no later callback after cancellation");
    Ok(())
}

#[cfg(feature = "verification")]
fn check_profile_stop(session: &CatalogQuerySession<'_>) -> TestResult {
    use p4kx_export::catalog_queries::equipment::SeedMode;

    let parsed = session.parsed(None)?;
    for cancel in [false, true] {
        let token = CancelToken::new();
        let mut calls = 0;
        let mut reports = 0;
        let result = parsed.profile_loadout_windows(
            ALL,
            SeedMode::Enabled,
            Some(&token),
            |_| {
                calls += 1;
                if cancel {
                    token.cancel();
                    Ok(())
                } else {
                    Err(Stop::Visitor)
                }
            },
            |_| reports += 1,
        );
        assert_eq!(calls, 1, "no later callback");
        assert_eq!(reports, 0, "no completed window");
        if cancel {
            assert!(
                matches!(result, Err(Stop::Catalog(CatalogError::Cancelled))),
                "original cancellation"
            );
        } else {
            assert!(
                matches!(result, Err(Stop::Visitor)),
                "original visitor error"
            );
        }
    }
    Ok(())
}
