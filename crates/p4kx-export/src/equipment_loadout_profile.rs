// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::{self, Write as _};
use std::num::NonZeroUsize;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use p4kx_extraction::Archive;
use p4kx_testkit::watchdog;

use super::read::Query;
use super::visit::{self, parallel};
use super::{
    CatalogError, CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
    LoadoutOwnerSelection, LoadoutVisitSummary,
};
use crate::loadout::resolution::OWNERS_PER_BATCH;

type TestResult = Result<(), Box<dyn std::error::Error>>;
type ProfileResult = Result<LoadoutVisitSummary, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Default)]
pub(super) struct OwnerTimings(OnceLock<Mutex<Window>>);

#[derive(Default)]
struct Window {
    first: Option<Instant>,
    last: Option<Instant>,
    longest: Duration,
    owners: usize,
}

impl Window {
    fn record(&mut self, start: Instant, finish: Instant) {
        self.first = Some(self.first.map_or(finish, |first| first.min(finish)));
        self.last = Some(self.last.map_or(finish, |last| last.max(finish)));
        self.longest = self.longest.max(finish.duration_since(start));
        self.owners += 1;
    }

    fn wait(&self) -> Duration {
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
                .map_err(|_| crate::ExportAccountingError::ConflictingSourceDatum)?
                .record(start, finish);
        }
        Ok(())
    }
}

#[test]
fn uneven_owners_measure_the_longest_read_and_the_wait_after_first_completion() {
    let mut window = Window::default();
    let start = Instant::now();
    let short = Duration::from_millis(2);
    let long = Duration::from_millis(10);
    window.record(start, start + long);
    window.record(start, start + short);
    window.record(start + short, start + short + short);
    assert_eq!(window.owners, 3, "one duration per owner");
    assert_eq!(window.longest, long, "longest owner");
    assert_eq!(
        Some(window.wait()),
        long.checked_sub(short),
        "completion spread"
    );
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn bench_loadout_windows_default() -> TestResult {
    if p4kx_testkit::bench_enabled() {
        watchdog::start();
        profile(&Archive::open(p4kx_testkit::real_archive_path()?)?)?;
    }
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and configure Archive access"]
fn bench_loadout_windows_configured() -> TestResult {
    if p4kx_testkit::bench_enabled() {
        watchdog::start();
        profile(&Archive::open_with_key(
            p4kx_testkit::real_archive_path()?,
            Some(p4kx_testkit::real_archive_key()?),
        )?)?;
    }
    Ok(())
}

fn profile(archive: &Archive) -> TestResult {
    let session =
        CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let pool = rayon::ThreadPoolBuilder::new().num_threads(8).build()?;
    let summary = pool
        .install(|| {
            parsed.project_fallible(None, |archive, entry, forge| {
                windows(&Query {
                    archive,
                    entry,
                    forge,
                    cancel: None,
                })
            })
        })
        .map_err(|error| -> Box<dyn std::error::Error> { error })?;
    writeln!(
        io::stderr().lock(),
        "BENCH loadout owners={} rows={} incomplete={} gaps={}",
        summary.owner_count,
        summary.row_count,
        summary.owners_with_incomplete_dependencies,
        summary.coverage.incomplete_fields.len()
    )?;
    Ok(())
}

fn windows(query: &Query<'_>) -> ProfileResult {
    let selection = LoadoutOwnerSelection::Records(CatalogRecordSelection::All);
    let limit = NonZeroUsize::new(OWNERS_PER_BATCH).ok_or("positive window size")?;
    visit::with_ordered_roots(query, selection, |inputs, texts, ordered, summary| {
        let timings = inputs.timings.0.get_or_init(Mutex::default);
        let cache = inputs.records.as_ref().ok_or("multiple owners required")?;
        let _initial = cache.take_read_counts();
        let mut ordered = ordered.peekable();
        let mut index = 0;
        while ordered.peek().is_some() {
            let started = Instant::now();
            parallel::deliver(
                query,
                inputs,
                texts,
                ordered.by_ref().take(limit.get()),
                limit,
                summary,
                &mut |_| Ok::<_, CatalogError>(()),
            )?;
            let elapsed = started.elapsed();
            let window = std::mem::take(&mut *timings.lock().map_err(|_| "window timing lock")?);
            let reads = cache.take_read_counts();
            writeln!(
                io::stderr().lock(),
                "BENCH window={index} owners={} elapsed_us={} longest_us={} wait_us={} hits={} built={} rebuilt={} local_rebuilds={} concurrent={} excluded={}",
                window.owners,
                elapsed.as_micros(),
                window.longest.as_micros(),
                window.wait().as_micros(),
                reads.hits,
                reads.built,
                reads.rebuilt,
                reads.local_rebuilds,
                reads.concurrent,
                reads.excluded,
            )?;
            index += 1;
        }
        Ok(())
    })
}
