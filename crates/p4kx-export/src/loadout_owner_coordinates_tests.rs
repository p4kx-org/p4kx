// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use super::{AlignmentDependencyState, OwnerCoordinateCache, OwnerProjection, ReachedOwners};
use crate::CatalogError;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn only_complete_projections_within_the_budget_are_retained() {
    let mut cache = OwnerCoordinateCache::<u32>::new();
    cache.remaining_slots = 1;
    for state in [
        AlignmentDependencyState::IncompleteProjection,
        AlignmentDependencyState::UnreadableBody,
    ] {
        let projection = OwnerProjection {
            state,
            owners: Some(Vec::new()),
        };
        assert!(
            matches!(cache.retain(0, projection), ReachedOwners::Local(_)),
            "incomplete and failed reads must stay local"
        );
    }
    let empty = || OwnerProjection {
        state: AlignmentDependencyState::Complete,
        owners: Some(Vec::new()),
    };
    assert!(
        matches!(cache.retain(1, empty()), ReachedOwners::Cached),
        "one slot admits a complete empty projection"
    );
    assert!(
        matches!(cache.retain(2, empty()), ReachedOwners::Local(_)),
        "the next empty projection must not exceed the entry budget"
    );
    assert_eq!(
        cache.entries.keys().copied().collect::<Vec<_>>(),
        [1],
        "only the admitted Record remains cached"
    );
    assert_eq!(
        cache.remaining_slots, 0,
        "an empty projection still uses one slot"
    );
}

#[test]
fn complete_coordinates_skip_the_second_owner_read() -> TestResult {
    let mut cache = OwnerCoordinateCache::new();
    let mut reads = 0;
    for _ in 0..2 {
        let mut reached = BTreeMap::new();
        let values = cache.reach(&mut reached, 3, || {
            reads += 1;
            Ok(OwnerProjection {
                state: AlignmentDependencyState::Complete,
                owners: Some(vec![19, 23]),
            })
        })?;
        assert_eq!(
            values,
            Some([19, 23].as_slice()),
            "the exact ordered coordinates"
        );
    }
    assert_eq!(
        reads, 1,
        "a repeated complete physical role is projected once"
    );
    Ok(())
}

#[test]
fn incomplete_coordinates_are_rechecked_for_each_owner() -> TestResult {
    let mut cache = OwnerCoordinateCache::new();
    let mut reads = 0;
    for _ in 0..2 {
        let mut reached = BTreeMap::new();
        for _ in 0..2 {
            let values = cache.reach(&mut reached, 3, || {
                reads += 1;
                Ok(OwnerProjection {
                    state: AlignmentDependencyState::IncompleteProjection,
                    owners: Some(vec![19]),
                })
            })?;
            assert_eq!(
                values,
                Some([19].as_slice()),
                "partial rows stay owner-local"
            );
        }
    }
    assert_eq!(
        reads, 2,
        "incomplete results are reused only within their owner"
    );
    assert!(
        cache.entries.is_empty(),
        "no incomplete projection is shared"
    );
    Ok(())
}

#[test]
fn a_cancelled_read_does_not_publish_coordinates() {
    let mut cache = OwnerCoordinateCache::<u32>::new();
    let mut reached = BTreeMap::new();
    let read = cache.reach(&mut reached, 3, || Err(CatalogError::Cancelled));
    assert!(
        matches!(read, Err(CatalogError::Cancelled)),
        "the cancellation propagates"
    );
    assert!(
        reached.is_empty(),
        "failed reads publish no owner-local projection"
    );
    assert!(
        cache.entries.is_empty(),
        "failed reads publish no shared projection"
    );
}
