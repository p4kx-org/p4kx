// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Thread-local observation of synchronous contract GUID lookups.

use std::cell::Cell;
use std::time::Duration;

use crate::contract_guid_index::Operation;

/// Query-local index choice for a verification run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Strategy {
    /// Build the normal dependency map.
    #[default]
    Map,
    /// Read all physical candidates from the DataForge index.
    Direct,
}

/// Actual accesses in one query.
#[derive(Debug, Default, Clone, Copy)]
pub struct Counts {
    /// Candidate counts requested by preparation.
    pub candidate_counts: usize,
    /// Individual candidate positions requested by preparation.
    pub positions: usize,
    /// Place name publication requests, including misses.
    pub publications: usize,
    /// Reverse place searches.
    pub places: usize,
    /// Requests with no physical candidates.
    pub misses: usize,
    /// Time spent building the index.
    pub build: Duration,
    /// Time spent locating physical candidates.
    pub lookup: Duration,
    /// Estimated retained payload, excluding tree nodes and allocator metadata.
    pub payload: usize,
    /// Existing DataForge index at the start of direct lookup.
    pub indexed: bool,
}

thread_local! {
    static ACTIVE: Cell<Option<(Strategy, Counts)>> = const { Cell::new(None) };
}

struct Restore(Option<(Strategy, Counts)>);

impl Drop for Restore {
    fn drop(&mut self) {
        ACTIVE.set(self.0);
    }
}

/// Measures one synchronous query on the calling thread.
pub fn capture<T>(strategy: Strategy, read: impl FnOnce() -> T) -> (T, Counts) {
    let _scope = Restore(ACTIVE.replace(Some((strategy, Counts::default()))));
    let result = read();
    let (_, counts) = ACTIVE.take().unwrap_or_default();
    (result, counts)
}

pub(crate) fn direct() -> bool {
    ACTIVE
        .get()
        .is_some_and(|(strategy, _)| strategy == Strategy::Direct)
}

fn update(change: impl FnOnce(&mut Counts)) {
    if let Some((strategy, mut counts)) = ACTIVE.get() {
        change(&mut counts);
        ACTIVE.set(Some((strategy, counts)));
    }
}

pub(crate) fn built(elapsed: Duration, bytes: usize, indexed: bool) {
    update(|counts| {
        counts.build += elapsed;
        counts.payload = bytes;
        counts.indexed = indexed;
    });
}

pub(crate) fn lookup(operation: Operation, elapsed: Duration, missing: bool) {
    update(|counts| {
        match operation {
            Operation::Count => counts.candidate_counts += 1,
            Operation::Position => counts.positions += 1,
            Operation::Publish => counts.publications += 1,
            Operation::Place => counts.places += 1,
        }
        counts.lookup += elapsed;
        counts.misses += usize::from(missing);
    });
}
