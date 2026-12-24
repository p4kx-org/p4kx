// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ops::ControlFlow;
use std::sync::Arc;

use p4kx_extraction::{CanonicalReadObserver, DataForgeError, EvidenceMode, Record, RecordTree};
use p4kx_testkit::DataForgeBuilder;

use super::super::rows::Resources;
use super::{BodyReads, TestResult, fixture};
use crate::CatalogError;
use crate::catalog_queries::{CatalogRecordCoverage, CatalogRecordSelection};

fn values(
    database: &DataForgeBuilder,
    selection: CatalogRecordSelection,
    expected_owners: usize,
) -> TestResult<BodyReads> {
    let (result, reads) = super::trace(database, selection, |query, observers| {
        query.project::<Resources, _>(EvidenceMode::ValuesOnly, observers, |batch, _| {
            assert_eq!(batch.table.rows.len(), expected_owners, "readable owners");
            assert_eq!(
                batch.dependencies,
                CatalogRecordCoverage::default(),
                "group reads do not assess dependency coverage"
            );
            Ok(())
        })
    })?;
    result?;
    Ok(reads)
}

#[test]
fn resource_values_read_each_group_once_on_demand() -> TestResult {
    let database = fixture::database(false, false);
    let all = CatalogRecordSelection::All;
    assert_eq!(
        values(&database, all, 2)?,
        [(0, true), (1, true), (4, true), (5, true)],
        "both owners share a group survey"
    );
    assert!(
        values(&database, CatalogRecordSelection::RecordIndex(2), 0)?.is_empty(),
        "a non-resource selection reads no bodies"
    );
    assert_eq!(
        values(&fixture::database(true, false), all, 0)?,
        [(0, false), (1, false)],
        "failed owners demand no groups"
    );
    assert_eq!(
        values(&fixture::database(false, true), all, 2)?,
        [(0, true), (1, true), (4, false), (5, false)],
        "failed group bodies are attempted only once"
    );
    Ok(())
}

struct Stop;

impl CanonicalReadObserver for Stop {
    fn observe(
        &self,
        _record: &Record<'_>,
        _outcome: Result<&RecordTree<'_>, &DataForgeError>,
    ) -> ControlFlow<()> {
        ControlFlow::Break(())
    }
}

#[test]
fn stopping_a_group_observer_cancels_the_query() -> TestResult {
    for mode in [EvidenceMode::Checked, EvidenceMode::ValuesOnly] {
        let (result, reads) = super::trace(
            &fixture::database(false, false),
            CatalogRecordSelection::RecordIndex(0),
            |query, mut observers| {
                observers.groups = Some(Arc::new(Stop));
                query.project::<Resources, _>(mode, observers, |_, _| Ok(()))
            },
        )?;
        assert_eq!(reads, [(0, true)], "readable owner before group demand");
        assert!(
            matches!(result, Err(CatalogError::Cancelled)),
            "stopped group observer must cancel {mode:?}"
        );
    }
    Ok(())
}
