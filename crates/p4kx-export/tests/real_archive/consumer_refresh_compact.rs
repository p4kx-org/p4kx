// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;
use std::fmt::Debug;
use std::time::Instant;

use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use p4kx_extraction::{Archive, ArchiveWatch, CancelToken, Language};

use super::super as refresh;
use super::{ALL, Digest, ReadScope, Routes, Schedule, TestResult, mining, receipt};
use crate::real_archive_verification;

#[path = "compact_capture.rs"]
mod capture;
#[path = "compact_config.rs"]
mod config;
#[path = "compact_equipment.rs"]
mod equipment;
#[path = "compact_generation.rs"]
mod generation;
#[path = "compact_queries.rs"]
mod queries;
#[path = "compact_store.rs"]
mod store;
#[path = "compact_table.rs"]
mod table;
#[path = "compact_timeline.rs"]
mod timeline;

use capture::{Group, Pass, Run};
use config::{Access, Config};
use equipment::SlotCounts;
use generation::Generation;
use store::{Retention, Store};
use table::Table;
use timeline::Timeline;

const WINDOW: usize = 32;

struct Seed {
    store: Store,
    previous: Generation,
}

impl Seed {
    fn load(
        scratch: &Store,
        access: Access,
        archive: &Archive,
        expected: &str,
    ) -> TestResult<Self> {
        let identity = access.seed_binding(archive)?;
        let store = scratch.seed(&env::var("P4KX_COMPACT_SEED")?)?;
        let previous = Generation::load(&store, identity, expected)?;
        Ok(Self { store, previous })
    }
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_compact_generation_reuse() -> TestResult {
    let start = Instant::now();
    let access = Access::configured()?;
    let archive = access.open()?;
    let watch = ArchiveWatch::new(&archive);
    watch.check()?;
    let scratch = Store::scratch(archive.path(), &CancelToken::default())?;
    let seed = Seed::load(
        &scratch,
        access,
        &archive,
        &env::var("P4KX_COMPACT_GENERATION")?,
    )?;
    let verify = Instant::now();
    seed.previous.reuse(&seed.store)?;
    watch.check()?;
    let elapsed = start.elapsed();
    real_archive_verification::print_line(&format!(
        "compact reuse={} access={} elapsedNs={} validationNs={}",
        seed.previous.digest,
        access.name(),
        elapsed.as_nanos(),
        verify.elapsed().as_nanos()
    ));
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_compact_refresh() -> TestResult {
    let start = Instant::now();
    let config = Config::read()?;
    let timeline = Timeline::default();
    let opening = Instant::now();
    let archive = config.access.open()?;
    let watch = ArchiveWatch::new(&archive);
    watch.check()?;
    timeline.record("archive", "open", opening)?;
    let token = CancelToken::default();
    let scratch = Store::scratch(archive.path(), &token)?;
    let seed = if !config.rebuild && config.pass != Pass::Oracle {
        let loading = Instant::now();
        let seed = Seed::load(
            &scratch,
            config.access,
            &archive,
            config
                .generation
                .as_deref()
                .ok_or("missing serial generation")?,
        )?;
        timeline.record("miningLocations", "cacheManifest", loading)?;
        Some(seed)
    } else {
        None
    };
    scratch.with_candidate(|root| {
        let run = Run {
            root,
            seed: seed.as_ref(),
            pass: config.pass,
            timeline: &timeline,
        };
        execute(&config, &run, &archive, &watch, &token, start)?;
        if config.pass != Pass::Oracle {
            timeline.report(start)?;
        }
        if config.retain_seed {
            let name = root
                .path()
                .file_name()
                .and_then(|part| part.to_str())
                .ok_or("private seed name")?;
            real_archive_verification::print_line(&format!("compact seed={name}"));
            return Ok(Retention::Seed);
        }
        Ok(Retention::Discard)
    })
}

fn execute(
    config: &Config,
    run: &Run<'_>,
    archive: &Archive,
    watch: &ArchiveWatch,
    token: &CancelToken,
    start: Instant,
) -> TestResult {
    let build = archive.build().ok_or("missing Archive Build")?;
    let cancel = Some(token);
    let opening = Instant::now();
    let session = CatalogQuerySession::open(
        archive,
        CatalogLanguageSelection::Selected(&[Language::English]),
        cancel,
    )?;
    run.timeline.record("session", "open", opening)?;
    let parsing = Instant::now();
    let parsed = session.parsed(cancel)?;
    run.timeline.record("session", "parse", parsing)?;
    let scope = ReadScope {
        parsed: &parsed,
        build,
        cancel,
    };
    let workers = rayon::current_num_threads();
    real_archive_verification::print_line(&format!(
        "compact plan={:?} access={} rebuild={} workers={workers} window={WINDOW} openMillis={} pass={:?}",
        config.plan,
        config.access.name(),
        config.rebuild,
        start.elapsed().as_millis(),
        config.pass
    ));
    let batch = collect(config, run, &scope, watch, token, start)?;
    if config.pass != Pass::Oracle {
        let generation = Generation::finish(
            run.root,
            batch.pending,
            batch.counts,
            run.timeline,
            config.access.binding(archive)?,
            config.generation.as_deref(),
        )?;
        let check = || -> TestResult {
            watch.check()?;
            refresh::checkpoint(cancel)
        };
        generation.publish(run.root, run.timeline, check)?;
        let elapsed = start.elapsed();
        run.timeline.record("refresh", "criticalPath", start)?;
        generation.report(elapsed.as_nanos());
    }
    Ok(())
}

struct Batch {
    pending: Vec<Table>,
    counts: SlotCounts,
}

fn collect(
    config: &Config,
    run: &Run<'_>,
    scope: &ReadScope<'_, '_>,
    watch: &ArchiveWatch,
    token: &CancelToken,
    start: Instant,
) -> TestResult<Batch> {
    let mut counts = SlotCounts::default();
    let queries = Instant::now();
    let groups = config.plan.run(
        run.timeline,
        || equipment::index(scope, run),
        || queries::contracts(scope, run),
        || equipment::slots(scope, run, &mut counts),
        || queries::extras(scope, run, config.rebuild),
    )?;
    run.timeline.record("queries", "criticalPath", queries)?;
    watch.check()?;
    refresh::checkpoint(scope.cancel)?;
    let mut pending = Vec::new();
    let receipts = groups.map(|mut group| {
        pending.append(&mut group.tables);
        group.routes
    });
    if config.pass.verifies() {
        let validation = Instant::now();
        let digest = publish(
            run.root,
            config.reference.as_deref(),
            token,
            config.identity(scope)?,
            || Ok(receipts),
        )?;
        run.timeline.record("oracle", "validate", validation)?;
        real_archive_verification::print_line(&format!(
            "compact digest={digest} elapsedMillis={}",
            start.elapsed().as_millis()
        ));
    }
    Ok(Batch { pending, counts })
}

fn publish(
    cache: &Store,
    expected: Option<&str>,
    cancel: &CancelToken,
    mut digest: Digest,
    read: impl FnOnce() -> TestResult<[Routes; 4]>,
) -> TestResult<String> {
    refresh::checkpoint(Some(cancel))?;
    for group in read()? {
        group.publish(&mut digest)?;
    }
    let result = digest.finish()?;
    if expected.is_some_and(|reference| reference != result) {
        return Err("compact refresh differs from serial".into());
    }
    refresh::checkpoint(Some(cancel))?;
    let staged = cache.stage(result.as_bytes())?;
    cache.publish(staged, "compact.sha256", || {
        refresh::checkpoint(Some(cancel))
    })?;
    receipt::verify_cache(&cache.path().join("compact.sha256"), &result)?;
    Ok(result)
}

fn snapshot_frame(digest: &mut Digest, snapshot: &impl Debug) -> TestResult {
    digest.frame(&format_args!("{snapshot:?}"))
}

#[path = "consumer_refresh_compact_tests.rs"]
mod tests;
