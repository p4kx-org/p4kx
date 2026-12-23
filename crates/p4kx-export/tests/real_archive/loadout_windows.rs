// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::{self, Write as _};
use std::time::Instant;

use p4kx_export::catalog_queries::equipment::{LoadoutOwnerSelection, LoadoutWindow, SeedMode};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, OriginArtifactDigest, OriginDigestWriter, ProvenanceMode};
use p4kx_testkit::watchdog;
use rayon::ThreadPoolBuilder;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn bench_loadout_windows_default() -> TestResult {
    if p4kx_testkit::bench_enabled() {
        watchdog::start();
        compare(&Archive::open(p4kx_testkit::real_archive_path()?)?)?;
    }
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn bench_loadout_windows_configured() -> TestResult {
    if p4kx_testkit::bench_enabled() {
        watchdog::start();
        compare(&Archive::open_with_key(
            p4kx_testkit::real_archive_path()?,
            Some(p4kx_testkit::real_archive_key()?),
        )?)?;
    }
    Ok(())
}

fn compare(archive: &Archive) -> TestResult {
    let session =
        CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let pool = ThreadPoolBuilder::new().num_threads(8).build()?;
    let seeded = pool.install(|| profile(&parsed, SeedMode::Enabled))?;
    let unseeded = pool.install(|| profile(&parsed, SeedMode::Disabled))?;
    assert_eq!(
        seeded, unseeded,
        "identical owners, dependencies and terminal coverage"
    );
    Ok(())
}

fn profile(parsed: &ParsedCatalogQueries<'_>, mode: SeedMode) -> TestResult<OriginArtifactDigest> {
    let mut digest = OriginDigestWriter::new(io::sink());
    let mut index = 0;
    let mut written = Ok(());
    let start = Instant::now();
    let summary = parsed.profile_loadout_windows(
        LoadoutOwnerSelection::Records(CatalogRecordSelection::All),
        mode,
        None,
        |owner| -> TestResult {
            let inventory = &owner.source_inventory;
            assert_eq!(
                inventory.provenance_mode(),
                ProvenanceMode::MarkersOnly,
                "profile must use marker provenance"
            );
            assert_eq!(
                inventory.iter_sources().len(),
                0,
                "marker owner has physical sources"
            );
            assert_eq!(
                inventory.iter_uses().len(),
                0,
                "marker owner has physical uses"
            );
            serde_json::to_writer(
                &mut digest,
                &(
                    owner.record_index,
                    owner.entity_guid.stored(),
                    owner.entity_kind,
                    &owner.row,
                    &owner.dependencies,
                ),
            )?;
            Ok(())
        },
        |window| {
            if written.is_ok() {
                written = write_window(&window, index);
            }
            index += 1;
        },
    )?;
    written?;
    writeln!(
        io::stderr().lock(),
        "BENCH loadout seeded={} elapsed_ms={} windows={index} owners={} rows={} incomplete={} gaps={}",
        mode == SeedMode::Enabled,
        start.elapsed().as_millis(),
        summary.owner_count,
        summary.row_count,
        summary.owners_with_incomplete_dependencies,
        summary.coverage.incomplete_fields.len()
    )?;
    writeln!(digest, "{summary:?}")?;
    Ok(digest.finish()?)
}

fn write_window(window: &LoadoutWindow, index: usize) -> io::Result<()> {
    let reads = &window.reads;
    writeln!(
        io::stderr().lock(),
        "BENCH window={index} owners={} elapsed_us={} longest_us={} completion_spread_us={} long_owners={} seeded={} seed_hits={} evicted={} hits={} built={} rebuilt={} local_rebuilds={} concurrent={} excluded={}",
        window.owners,
        window.elapsed.as_micros(),
        window.longest.as_micros(),
        window.completion_spread.as_micros(),
        window.long_owners,
        reads.seeded,
        reads.seed_hits,
        reads.evicted,
        reads.hits,
        reads.built,
        reads.rebuilt,
        reads.local_rebuilds,
        reads.concurrent,
        reads.excluded,
    )
}
