// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::mem;
use std::num::NonZeroUsize;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use p4kx_assembly::{LoadoutReadCounts, LoadoutRecordCache};
use p4kx_extraction::CancelToken;

use super::read::Query;
use super::visit::parallel;
use super::{
    CatalogError, LoadoutOwnerSelection, LoadoutOwnerSnapshot, LoadoutVisitSummary,
    ParsedCatalogQueries, roots,
};
use crate::ExportAccountingError;
use crate::loadout::resolution::OWNERS_PER_BATCH;

const LONG_OWNER: Duration = Duration::from_millis(100);

/// Controls whether the visit retains already admitted item roots.
#[derive(Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SeedMode {
    /// Apply normal cache admission and limits.
    Enabled,
    /// Drop original roots after selection.
    Disabled,
}

/// Completion times and cache work for one delivered owner window.
#[derive(Debug)]
#[non_exhaustive]
pub struct LoadoutWindow {
    /// Number of successfully resolved owner visits, including missing rows.
    pub owners: usize,
    /// Read and delivery time across the window.
    pub elapsed: Duration,
    /// Longest individual owner read.
    pub longest: Duration,
    /// Time from the first to last read completion across all worker waves.
    pub completion_spread: Duration,
    /// Owner reads lasting at least 100 milliseconds.
    pub long_owners: usize,
    /// Record activity since the preceding delivery, including initial seeds in the first window.
    pub reads: LoadoutReadCounts,
}

#[derive(Default)]
pub(super) struct OwnerTimings(OnceLock<Mutex<Window>>);

#[derive(Default)]
struct Window {
    first: Option<Instant>,
    last: Option<Instant>,
    longest: Duration,
    owners: usize,
    long_owners: usize,
}

impl Window {
    fn record(&mut self, start: Instant, finish: Instant) {
        self.first = Some(self.first.map_or(finish, |first| first.min(finish)));
        self.last = Some(self.last.map_or(finish, |last| last.max(finish)));
        let elapsed = finish.duration_since(start);
        self.longest = self.longest.max(elapsed);
        self.long_owners += usize::from(elapsed >= LONG_OWNER);
        self.owners += 1;
    }

    fn completion_spread(&self) -> Duration {
        match (self.first, self.last) {
            (Some(first), Some(last)) => last.duration_since(first),
            _ => Duration::ZERO,
        }
    }
}

impl OwnerTimings {
    pub(super) fn start(&self) -> Option<Instant> {
        self.0.get().map(|_| Instant::now())
    }

    pub(super) fn finish(&self, start: Option<Instant>) -> Result<(), CatalogError> {
        if let (Some(window), Some(start)) = (self.0.get(), start) {
            let finish = Instant::now();
            window
                .lock()
                .map_err(|_| ExportAccountingError::ConflictingSourceDatum)?
                .record(start, finish);
        }
        Ok(())
    }

    pub(super) fn publish(
        &self,
        start: Option<Instant>,
        cache: Option<&LoadoutRecordCache<'_>>,
        report: &mut Option<&mut dyn FnMut(LoadoutWindow)>,
    ) -> Result<(), CatalogError> {
        if let (Some(window), Some(start), Some(report)) = (self.0.get(), start, report) {
            let elapsed = start.elapsed();
            let sample = mem::take(
                &mut *window
                    .lock()
                    .map_err(|_| ExportAccountingError::ConflictingSourceDatum)?,
            );
            report(LoadoutWindow {
                owners: sample.owners,
                elapsed,
                longest: sample.longest,
                completion_spread: sample.completion_spread(),
                long_owners: sample.long_owners,
                reads: cache.map_or_default(LoadoutRecordCache::take_read_counts),
            });
        }
        Ok(())
    }
}

impl ParsedCatalogQueries<'_> {
    /// Profiles the normal bounded parallel owner visit at its maximum window size.
    ///
    /// # Errors
    /// Returns Archive, query, cancellation or visitor errors at their original boundaries.
    pub fn profile_loadout_windows<E: From<CatalogError>>(
        &self,
        selection: LoadoutOwnerSelection<'_>,
        seeds: SeedMode,
        cancel: Option<&CancelToken>,
        mut visit: impl FnMut(&LoadoutOwnerSnapshot) -> Result<(), E>,
        mut report: impl FnMut(LoadoutWindow),
    ) -> Result<LoadoutVisitSummary, E> {
        self.project_fallible(cancel, |archive, entry, forge| {
            let query = Query {
                archive,
                entry,
                forge,
                cancel,
            };
            let limit = NonZeroUsize::new(OWNERS_PER_BATCH)
                .ok_or_else(|| CatalogError::from(ExportAccountingError::ConflictingSourceDatum))?;
            roots::with_profiled_roots(
                &query,
                selection,
                NonZeroUsize::MIN,
                Some(seeds),
                |inputs, texts, owners, summary| {
                    inputs.timings.0.get_or_init(Mutex::default);
                    let delivery = parallel::Delivery {
                        visit: &mut visit,
                        report: Some(&mut report),
                    };
                    parallel::deliver(&query, inputs, texts, owners, limit, summary, delivery)
                },
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{LONG_OWNER, Window};

    #[test]
    fn completion_spread_spans_worker_waves_and_counts_the_threshold() {
        let mut window = Window::default();
        let start = Instant::now();
        let short = Duration::from_millis(2);
        window.record(start, start + LONG_OWNER);
        window.record(start, start + short);
        window.record(start + short, start + short + short);
        assert_eq!(window.owners, 3, "one duration per owner");
        assert_eq!(window.long_owners, 1, "inclusive threshold");
        assert_eq!(window.longest, LONG_OWNER, "longest owner");
        assert_eq!(
            Some(window.completion_spread()),
            LONG_OWNER.checked_sub(short),
            "completion spread"
        );
    }
}
