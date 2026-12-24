// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Bounded parallel resolution with ordered delivery on the caller.

use std::num::NonZeroUsize;

use p4kx_extraction::{Archive, CancelToken, DataForgeEntry};
use rayon::prelude::*;

use super::{
    CatalogError, CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage,
    LoadoutOwnerSelection, LoadoutOwnerSnapshot, LoadoutVisitSummary, ParsedCatalogQueries, Query,
    ResolverInputs, Texts, Wanted, checkpoint, read_owner, visit_owners,
};
use crate::loadout::resolution::OWNERS_PER_BATCH;

/// Resolves up to `window` owners ahead using Rayon and visits them in canonical order.
///
/// The callback runs on the caller and may borrow local state. A failure stops delivery
/// immediately. Other reads in the current window may already have completed. A window of
/// one or a single Rayon worker reads one owner at a time. Larger windows retain
/// more rows and worker caches. Each batch holds at most 32 owners.
///
/// # Errors
/// Returns input, Archive-change, cancellation or visitor errors.
pub fn visit_loadout_owners_parallel<E: From<CatalogError>>(
    archive: &Archive,
    selection: LoadoutOwnerSelection<'_>,
    window: NonZeroUsize,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(&LoadoutOwnerSnapshot) -> Result<(), E>,
) -> Result<LoadoutVisitSummary, E> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .visit_loadout_owners_parallel(selection, window, cancel, visit)
}

/// Visits bounded parallel Loadout results using a decoded Entry.
/// See [`visit_loadout_owners_parallel`] for ordering and read-ahead.
///
/// # Errors
/// Returns the errors of [`visit_loadout_owners_parallel`] or an origin mismatch.
pub fn visit_loadout_owners_parallel_from<E: From<CatalogError>>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: LoadoutOwnerSelection<'_>,
    window: NonZeroUsize,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(&LoadoutOwnerSnapshot) -> Result<(), E>,
) -> Result<LoadoutVisitSummary, E> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .visit_loadout_owners_parallel(selection, window, cancel, visit)
}

impl CatalogQuerySession<'_> {
    /// Visits bounded parallel Loadout results from this Archive session.
    /// See [`visit_loadout_owners_parallel`] for ordering and read-ahead.
    ///
    /// # Errors
    /// Returns the errors of [`visit_loadout_owners_parallel`].
    pub fn visit_loadout_owners_parallel<E: From<CatalogError>>(
        &self,
        selection: LoadoutOwnerSelection<'_>,
        window: NonZeroUsize,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&LoadoutOwnerSnapshot) -> Result<(), E>,
    ) -> Result<LoadoutVisitSummary, E> {
        self.parsed(cancel)?
            .visit_loadout_owners_parallel(selection, window, cancel, visit)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Visits bounded parallel Loadout results using this parsed DataForge.
    /// See [`visit_loadout_owners_parallel`] for ordering and read-ahead.
    ///
    /// # Errors
    /// Returns the errors of [`visit_loadout_owners_parallel`].
    pub fn visit_loadout_owners_parallel<E: From<CatalogError>>(
        &self,
        selection: LoadoutOwnerSelection<'_>,
        window: NonZeroUsize,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&LoadoutOwnerSnapshot) -> Result<(), E>,
    ) -> Result<LoadoutVisitSummary, E> {
        self.visit_with_survey(selection, window, NonZeroUsize::MIN, cancel, visit)
    }

    /// Surveys Item declarations in parallel before resolving owners in parallel.
    /// Both stages respect the requested window. Admission uses at most eight workers.
    /// This can compete with concurrent readers and increase total CPU time.
    ///
    /// # Errors
    /// Returns the errors of [`visit_loadout_owners_parallel`].
    pub fn visit_loadout_owners_with_parallel_survey<E: From<CatalogError>>(
        &self,
        selection: LoadoutOwnerSelection<'_>,
        window: NonZeroUsize,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&LoadoutOwnerSnapshot) -> Result<(), E>,
    ) -> Result<LoadoutVisitSummary, E> {
        self.visit_with_survey(selection, window, window, cancel, visit)
    }

    fn visit_with_survey<E: From<CatalogError>>(
        &self,
        selection: LoadoutOwnerSelection<'_>,
        window: NonZeroUsize,
        survey_window: NonZeroUsize,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&LoadoutOwnerSnapshot) -> Result<(), E>,
    ) -> Result<LoadoutVisitSummary, E> {
        self.project_fallible(cancel, |archive, entry, forge| {
            visit_owners(
                &Query {
                    archive,
                    entry,
                    forge,
                    cancel,
                },
                selection,
                window,
                survey_window,
                visit,
            )
        })
    }
}

pub(in super::super) struct Delivery<'visit, F> {
    pub(in super::super) visit: &'visit mut F,
    #[cfg(feature = "verification")]
    pub(in super::super) report:
        Option<&'visit mut dyn FnMut(super::super::profile::LoadoutWindow)>,
}

pub(in super::super) fn deliver<E: From<CatalogError>>(
    query: &Query<'_>,
    inputs: &ResolverInputs<'_>,
    texts: &Texts<'_>,
    ordered: impl Iterator<Item = Wanted>,
    window: NonZeroUsize,
    summary: &mut LoadoutVisitSummary,
    delivery: Delivery<'_, impl FnMut(&LoadoutOwnerSnapshot) -> Result<(), E>>,
) -> Result<(), E> {
    let visit = delivery.visit;
    ordered_windows(
        query,
        #[cfg(feature = "verification")]
        inputs,
        ordered,
        window,
        |want| {
            let mut coverage = CatalogRecordCoverage::default();
            let owner = read_owner(query, inputs, texts, want, &mut coverage)?;
            Ok((owner, coverage))
        },
        |_, (owner, coverage)| {
            merge_coverage(&mut summary.coverage, coverage);
            summary.deliver(&owner, visit)
        },
        #[cfg(feature = "verification")]
        delivery.report,
    )
}

pub(in super::super) fn ordered_windows<T: Send, E: From<CatalogError>>(
    query: &Query<'_>,
    #[cfg(feature = "verification")] inputs: &ResolverInputs<'_>,
    mut ordered: impl Iterator<Item = Wanted>,
    window: NonZeroUsize,
    read: impl Fn(Wanted) -> Result<T, CatalogError> + Sync,
    mut deliver: impl FnMut(Wanted, T) -> Result<(), E>,
    #[cfg(feature = "verification")] mut report: Option<
        &mut dyn FnMut(super::super::profile::LoadoutWindow),
    >,
) -> Result<(), E> {
    let read = |want| {
        checkpoint(query.cancel)?;
        read(want)
    };
    let mut deliver = |want, row| {
        checkpoint(query.cancel)?;
        deliver(want, row)
    };
    if window == NonZeroUsize::MIN || rayon::current_num_threads() == 1 {
        for want in ordered {
            #[cfg(feature = "verification")]
            let start = inputs.timings.start();
            deliver(want, read(want)?)?;
            #[cfg(feature = "verification")]
            inputs
                .timings
                .publish(start, inputs.records.as_ref(), &mut report)?;
        }
        return Ok(());
    }
    let limit = window.get().min(OWNERS_PER_BATCH);
    let mut batch = Vec::new();
    let mut results = Vec::new();
    loop {
        batch.clear();
        batch.extend(ordered.by_ref().take(limit));
        if batch.is_empty() {
            return Ok(());
        }
        #[cfg(feature = "verification")]
        let start = inputs.timings.start();
        batch
            .par_iter()
            .copied()
            .map(&read)
            .collect_into_vec(&mut results);
        #[expect(
            clippy::iter_with_drain,
            reason = "The next window reuses the result allocation"
        )]
        for (&want, result) in batch.iter().zip(results.drain(..)) {
            deliver(want, result?)?;
        }
        #[cfg(feature = "verification")]
        inputs
            .timings
            .publish(start, inputs.records.as_ref(), &mut report)?;
    }
}

fn merge_coverage(summary: &mut CatalogRecordCoverage, coverage: CatalogRecordCoverage) {
    summary
        .unreadable_headers
        .extend(coverage.unreadable_headers);
    summary.unreadable_bodies.extend(coverage.unreadable_bodies);
    summary.incomplete_fields.extend(coverage.incomplete_fields);
    summary.skipped_leftovers += coverage.skipped_leftovers;
}

impl LoadoutVisitSummary {
    fn deliver<E>(
        &mut self,
        owner: &LoadoutOwnerSnapshot,
        visit: &mut impl FnMut(&LoadoutOwnerSnapshot) -> Result<(), E>,
    ) -> Result<(), E> {
        visit(owner)?;
        self.record_owner(owner.row.is_some(), &owner.dependencies);
        Ok(())
    }
}
