// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ops::ControlFlow;
use std::sync::{Arc, Mutex};

use p4kx_extraction::{
    Archive, CanonicalReadObserver, DataForgeEntry, DataForgeError, Record, RecordTree,
};
use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntry};

use super::read::{Observers, Query};
use super::rows::{Compositions, Elements, Projector, Resources};
use super::snapshot::MiningDefinitionSnapshot;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
};
use crate::catalog_query_session::CatalogQuerySource;

#[path = "mining_definition_query_trace_fixture.rs"]
mod fixture;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
type BodyReads = Vec<(u32, bool)>;

#[derive(Default)]
struct Capture(Mutex<BodyReads>);

impl CanonicalReadObserver for Capture {
    fn observe(
        &self,
        record: &Record<'_>,
        outcome: Result<&RecordTree<'_>, &DataForgeError>,
    ) -> ControlFlow<()> {
        let Ok(mut rows) = self.0.lock() else {
            return ControlFlow::Break(());
        };
        rows.push((record.index(), outcome.is_ok()));
        ControlFlow::Continue(())
    }
}

struct ResultSummary {
    rows: usize,
    coverage: CatalogRecordCoverage,
    dependencies: CatalogRecordCoverage,
    reads: BodyReads,
}

fn open(database: &DataForgeBuilder) -> TestResult<(tempfile::TempDir, Archive)> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("source.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .write_to(&path)?;
    Ok((folder, Archive::open(path)?))
}

fn trace<T>(
    database: &DataForgeBuilder,
    selection: CatalogRecordSelection,
    run: impl FnOnce(Query<'_>, Observers) -> T,
) -> TestResult<(T, BodyReads)> {
    let (_folder, archive) = open(database)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let capture = Arc::new(Capture::default());
    let observers = Observers {
        owners: Some(capture.clone()),
        groups: Some(capture.clone()),
    };
    let query = Query {
        archive: &archive,
        entry: CatalogQuerySource::full_for_test(&entry),
        forge: &forge,
        selection,
        requested_languages: &[],
        cancel: None,
    };
    let result = run(query, observers);
    let reads = std::mem::take(&mut *capture.0.lock().map_err(|_| "read observer poisoned")?);
    Ok((result, reads))
}

fn observe<P: Projector>(
    database: &DataForgeBuilder,
    selection: CatalogRecordSelection,
    inspect: impl for<'source> FnOnce(&MiningDefinitionSnapshot<'source, P::Row<'source>>),
) -> TestResult<ResultSummary> {
    let (result, reads) = trace(database, selection, |query, observers| {
        query.run::<P, _>(observers, |snapshot| {
            inspect(&snapshot);
            let MiningDefinitionSnapshot {
                rows,
                coverage,
                dependency_coverage,
                ..
            } = snapshot;
            (rows.len(), coverage, dependency_coverage)
        })
    })?;
    let (rows, coverage, dependencies) = result?;
    Ok(ResultSummary {
        rows,
        coverage,
        dependencies,
        reads,
    })
}

#[test]
fn values_skip_the_resource_field_inventory_and_optional_element_observations() -> TestResult {
    use crate::catalog_read::original::OriginalValueFact;
    use crate::options::CatalogStage;
    use crate::variants::observation::Observer;

    let (_folder, archive) = open(&fixture::database(false, false))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let all = CatalogRecordSelection::All;
    let observer = Observer::default();
    let stage = CatalogStage::ExportHealth;
    let _ = observer.phase(stage);
    parsed
        .values_only()
        .with_resource_types(all, None, |values| {
            assert_eq!(values.rows.len(), 2, "both physical resources");
            for row in values.rows {
                assert_eq!(
                    row.group_guids().value().map(Vec::len),
                    Some(1),
                    "required groups"
                );
            }
        })?;
    let values = observer.phase(stage).ok_or("values survey")?;
    assert_eq!(values.reads.walks, 0, "no optional field inventory");
    parsed.with_resource_types(all, None, |checked| {
        assert_eq!(checked.rows().len(), 2, "checked owners");
    })?;
    let checked = observer.phase(stage).ok_or("checked survey")?;
    assert_eq!(checked.reads.walks, 2, "checked resource inventories");

    let before = OriginalValueFact::observation_count();
    parsed
        .values_only()
        .with_mineable_elements(all, None, |batch| {
            assert_eq!(batch.rows.len(), 1, "element owner");
        })?;
    assert_eq!(
        OriginalValueFact::observation_count(),
        before,
        "no optional element uses"
    );
    parsed.with_mineable_elements(all, None, |_| ())?;
    assert!(
        OriginalValueFact::observation_count() > before,
        "checked field uses"
    );
    Ok(())
}

#[test]
fn values_distinguish_owner_failures_from_missing_memberships() -> TestResult {
    use p4kx_extraction::EvidenceMode;

    for (broken_resources, broken_groups) in [(true, false), (false, true)] {
        let (_folder, archive) = open(&fixture::database(broken_resources, broken_groups))?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let all = CatalogRecordSelection::All;
        parsed
            .values_only()
            .with_resource_types(all, None, |values| {
                if broken_resources {
                    assert!(values.rows.is_empty(), "failed owners have no rows");
                    assert_eq!(
                        values.selection.unreadable_bodies,
                        [0, 1],
                        "both failed owners"
                    );
                } else {
                    assert!(
                        values.selection.unreadable_bodies.is_empty(),
                        "readable owners"
                    );
                    assert_eq!(values.rows.len(), 2, "recoverable group failures");
                    for row in values.rows {
                        let groups = row.group_guids();
                        assert_eq!(
                            groups.value().map(Vec::len),
                            Some(0),
                            "no readable membership"
                        );
                        assert_eq!(
                            groups.origin().evidence_mode(),
                            EvidenceMode::ValuesOnly,
                            "unknown membership"
                        );
                    }
                }
            })?;
        parsed.with_resource_types(all, None, |checked| {
            let expected: &[u32] = if broken_groups { &[4, 5] } else { &[] };
            assert_eq!(
                checked.dependency_coverage().unreadable_bodies,
                expected,
                "checked dependencies"
            );
        })?;
    }
    Ok(())
}

#[test]
fn resources_read_only_selected_owners_and_required_reverse_groups_once() -> TestResult {
    let database = fixture::database(false, false);
    let result = observe::<Resources>(&database, CatalogRecordSelection::All, |_| {})?;
    assert_eq!(result.rows, 2, "All selected resource owners are returned");
    assert_eq!(
        result.reads,
        [(0, true), (1, true), (4, true), (5, true)],
        "Only resource owners and required groups are read"
    );
    assert_eq!(
        result.coverage.unreadable_bodies.len(),
        0,
        "Readable owners have no body failures"
    );
    assert_eq!(
        result.dependencies.unreadable_bodies.len(),
        0,
        "Readable group dependencies have no body failures"
    );
    let result = observe::<Resources>(&database, CatalogRecordSelection::RecordIndex(1), |_| {})?;
    assert_eq!(
        result.rows, 1,
        "Physical selection returns one resource owner"
    );
    assert_eq!(
        result.reads,
        [(1, true), (4, true), (5, true)],
        "Physical selection reads no sibling resource body"
    );
    Ok(())
}

#[test]
fn elements_and_compositions_never_read_resource_group_or_foreign_bodies() -> TestResult {
    let database = fixture::database(false, true);
    let elements = observe::<Elements>(&database, CatalogRecordSelection::All, |_| {})?;
    assert_eq!(elements.rows, 1, "The selected element is returned");
    assert_eq!(
        elements.reads,
        [(2, true)],
        "Element queries read only element bodies"
    );
    assert_eq!(
        elements.dependencies.unreadable_bodies.len(),
        0,
        "Element queries demand no group bodies"
    );
    let compositions = observe::<Compositions>(&database, CatalogRecordSelection::All, |_| {})?;
    assert_eq!(compositions.rows, 1, "The selected composition is returned");
    assert_eq!(
        compositions.reads,
        [(3, true)],
        "Composition queries read only composition bodies"
    );
    assert_eq!(
        compositions.dependencies.unreadable_bodies.len(),
        0,
        "Composition queries demand no group bodies"
    );
    Ok(())
}

#[test]
fn absent_and_failed_selected_owners_do_not_trigger_group_bodies() -> TestResult {
    let database = fixture::database(true, false);
    let absent = observe::<Resources>(&database, CatalogRecordSelection::RecordIndex(2), |_| {})?;
    assert_eq!(absent.rows, 0, "Foreign family selection yields no owner");
    assert_eq!(
        absent.reads.len(),
        0,
        "Foreign family selection reads no body"
    );
    let failed = observe::<Resources>(&database, CatalogRecordSelection::RecordIndex(0), |_| {})?;
    assert_eq!(failed.rows, 0, "An unreadable selected owner yields no row");
    assert_eq!(
        failed.reads,
        [(0, false)],
        "Only the failed owner body was attempted"
    );
    assert_eq!(
        failed.coverage.unreadable_bodies,
        [0],
        "Owner failures retain exact physical identity"
    );
    assert_eq!(
        failed.dependencies.unreadable_bodies.len(),
        0,
        "Failed owners demand no groups"
    );
    let all_failed = observe::<Resources>(&database, CatalogRecordSelection::All, |_| {})?;
    assert_eq!(all_failed.rows, 0, "All failed owners yield no rows");
    assert_eq!(
        all_failed.reads,
        [(0, false), (1, false)],
        "Only failed owner bodies were attempted"
    );
    assert_eq!(
        all_failed.coverage.unreadable_bodies,
        [0, 1],
        "Each failed physical owner is reported"
    );
    assert_eq!(
        all_failed.dependencies.unreadable_bodies.len(),
        0,
        "No readable owners means no group demand"
    );
    Ok(())
}

#[test]
fn required_group_failures_are_reported_separately_from_owner_reads() -> TestResult {
    let result = observe::<Resources>(
        &fixture::database(false, true),
        CatalogRecordSelection::RecordIndex(0),
        |snapshot| {
            for row in snapshot.rows() {
                assert!(
                    !row.group_guids().origin().source_set_complete(),
                    "A failed survey cannot prove complete membership"
                );
                assert_eq!(
                    row.group_guids().origin().contains_encrypted_source(),
                    None,
                    "Incomplete cleartext evidence remains unknown"
                );
            }
        },
    )?;
    assert_eq!(
        result.rows, 1,
        "Recoverable group failure retains its owner row"
    );
    assert_eq!(
        result.reads,
        [(0, true), (4, false), (5, false)],
        "Only the owner and necessary groups are attempted"
    );
    assert_eq!(
        result.coverage.unreadable_bodies.len(),
        0,
        "Group failure is separate from owner-body coverage"
    );
    assert_eq!(
        result.dependencies.unreadable_bodies,
        [4, 5],
        "Both failed group bodies retain physical identity"
    );
    Ok(())
}

#[path = "mining_process_query_trace.rs"]
mod processes;
#[path = "mining_resource_query_trace.rs"]
mod resources;
