// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Timings of the lookups, the DataForge and the Extraction on a real Archive, printed to stderr
//! as `BENCH` lines; run with `--ignored --nocapture --test-threads 1 bench_` (ADR-0137).

use std::hint::black_box;
use std::num::NonZeroUsize;
use std::time::Duration;

use p4kx_extraction::{
    Archive, ConflictPolicy, DataForgeEntry, Entry, ExtractOptions, Filter, PathKeys,
    RecordExportOptions, TextureGroups, UnknownEntries, VerifyOptions, export_records, extract,
    select_entries, verify,
};
use p4kx_testkit::{ArchiveBuilder, TestEntry, bench, bench_once, real_archive_path};

use super::{TestResult, report};

const SAMPLE: usize = 10_000;
const LINEAR_SCAN_SAMPLE: usize = 50;
const EXTRACT_FILTER: &str = "objects\\spaceships\\ships\\aegs\\";

fn open() -> Result<Archive, Box<dyn std::error::Error>> {
    Ok(Archive::open_with_key(
        real_archive_path()?,
        Some(p4kx_testkit::real_archive_key()?),
    )?)
}

fn sample_positions(len: usize, count: usize) -> impl Iterator<Item = usize> {
    let count = count.min(len);
    let last = len.saturating_sub(1) as u128;
    let intervals = count.saturating_sub(1).max(1) as u128;
    (0..count).filter_map(move |i| usize::try_from(i as u128 * last / intervals).ok())
}

#[test]
fn samples_span_the_directory_without_repetition() {
    let positions = |len, count| sample_positions(len, count).collect::<Vec<_>>();
    assert_eq!(positions(0, 3), Vec::<usize>::new());
    assert_eq!(positions(3, 0), Vec::<usize>::new());
    assert_eq!(positions(1, 10), [0]);
    assert_eq!(positions(3, 10), [0, 1, 2]);
    assert_eq!(positions(10, 4), [0, 3, 6, 9]);
    assert_eq!(positions(usize::MAX, 2), [0, usize::MAX - 1]);
}

fn sampled_paths(archive: &Archive, count: usize) -> Vec<String> {
    let entries = archive.entries();
    sample_positions(entries.len(), count)
        .filter_map(|position| entries.get(position))
        .map(|entry| entry.path().replace('\\', "/").to_ascii_uppercase())
        .collect()
}

fn sample_label(operation: &str, paths: &[String]) -> Option<String> {
    if paths.is_empty() {
        report(&format!("skipped {operation}: empty path sample"));
        return None;
    }
    Some(format!("{operation} x{}", paths.len()))
}

fn per_item_ns(elapsed: Duration, items: usize) -> u128 {
    elapsed.as_nanos() / items.max(1) as u128
}

fn mib_per_second(bytes: u64, elapsed: Duration) -> u64 {
    let nanos = elapsed.as_nanos().max(1);
    u64::try_from(u128::from(bytes >> 20) * 1_000_000_000 / nanos).unwrap_or(u64::MAX)
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn bench_path_lookup() -> TestResult {
    if !p4kx_testkit::bench_enabled() {
        return Ok(());
    }
    let archive = open()?;
    let paths = sampled_paths(&archive, SAMPLE);
    let Some(label) = sample_label("path_index find", &paths) else {
        return Ok(());
    };
    bench("path_index build", 5, || PathKeys::new(&archive));
    let keys = PathKeys::new(&archive);
    let index = keys.index(&archive);
    let found = bench(&label, 20, || {
        let hits = paths
            .iter()
            .filter(|path| index.find(path).is_some())
            .count();
        assert_eq!(black_box(hits), paths.len(), "every sampled path is found");
    });
    let entries = archive.entries();
    let scanned: Vec<_> = sample_positions(entries.len(), LINEAR_SCAN_SAMPLE)
        .filter_map(|position| entries.get(position))
        .map(|entry| entry.path().to_ascii_uppercase())
        .collect();
    let linear_hit = |path: &str| {
        entries
            .iter()
            .any(|entry| entry.path().eq_ignore_ascii_case(path))
    };
    for path in &scanned {
        assert_eq!(linear_hit(path), index.find(path).is_some());
    }
    let Some(label) = sample_label("linear scan find", &scanned) else {
        return Ok(());
    };
    let scan = bench(&label, 5, || {
        let hits = scanned.iter().filter(|path| linear_hit(path)).count();
        assert_eq!(black_box(hits), scanned.len(), "every linear scan succeeds");
    });
    report(&format!(
        "BENCH path lookup per path: index {} ns, linear scan {} ns, {} Entries",
        per_item_ns(found.median(), paths.len()),
        per_item_ns(scan.median(), scanned.len()),
        archive.entries().len()
    ));
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn bench_select_entries() -> TestResult {
    if !p4kx_testkit::bench_enabled() {
        return Ok(());
    }
    let archive = open()?;
    for (operation, count, width) in [
        ("select_entries independent", LINEAR_SCAN_SAMPLE, 1),
        ("select_entries", 1, 1),
        ("select_entries", 100, 100),
        ("select_entries", 1000, 1000),
    ] {
        let paths = sampled_paths(&archive, count);
        let Some(label) = sample_label(operation, &paths) else {
            return Ok(());
        };
        let select = || select_sample(&archive, &paths, width);
        let expected = select()?;
        bench(&label, 5, || assert_eq!(select(), Ok(expected)));
    }
    Ok(())
}

fn select_sample(
    archive: &Archive,
    paths: &[String],
    width: usize,
) -> Result<usize, UnknownEntries> {
    let mut hits = 0;
    for request in paths.chunks(width) {
        hits += black_box(select_entries(archive, request)?).len();
    }
    Ok(hits)
}

#[test]
fn selection_samples_count_independent_queries_and_report_failures() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/a", "first"))
        .entry(TestEntry::stored("Data/b", "middle"))
        .entry(TestEntry::stored("DATA/A", "last"))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let mut paths = sampled_paths(&archive, LINEAR_SCAN_SAMPLE);
    assert_eq!(paths, ["DATA/A", "DATA/B", "DATA/A"]);
    assert_eq!(sample_label("single", &paths).as_deref(), Some("single x3"));
    assert!(sample_label("single", &[]).is_none());
    assert_eq!(select_sample(&archive, &paths, 1)?, 5);
    assert_eq!(select_sample(&archive, &paths, paths.len())?, 3);
    paths.push("missing".to_owned());
    assert_eq!(
        select_sample(&archive, &paths, 1),
        Err(UnknownEntries(vec!["missing".to_owned()]))
    );
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn bench_filter() -> TestResult {
    if !p4kx_testkit::bench_enabled() {
        return Ok(());
    }
    let archive = open()?;
    let groups = TextureGroups::build(&archive);
    for text in [EXTRACT_FILTER, "ship", "*.cgf", "objects/*/aegs/*gladius*"] {
        let filter = Filter::new(text);
        bench(&format!("filter select {text}"), 5, || {
            filter.select(&archive).len()
        });
        bench(&format!("filter select_with_parts {text}"), 5, || {
            filter.select_with_parts(&archive, &groups).len()
        });
    }
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn bench_dataforge_and_record_export() -> TestResult {
    if !p4kx_testkit::bench_enabled() {
        return Ok(());
    }
    let archive = open()?;
    bench("dataforge read", 3, || {
        DataForgeEntry::read(&archive).map(|entry| entry.path().len())
    });
    let entry = DataForgeEntry::read(&archive)?;
    bench("dataforge open", 5, || {
        entry.open().map(|forge| forge.record_count())
    });
    let forge = entry.open()?;
    let records: Vec<_> = forge.records().collect();
    let target = tempfile::tempdir()?;
    let options = RecordExportOptions {
        policy: ConflictPolicy::Overwrite,
        ..RecordExportOptions::default()
    };
    let (exported, elapsed) = bench_once("record export (all Records)", || {
        export_records(&forge, &records, target.path(), &options)
    });
    report(&format!(
        "BENCH record export: {} Records, {} Records/s, complete {}",
        records.len(),
        records.len() as u128 * 1_000_000_000 / elapsed.as_nanos().max(1),
        exported.is_complete()
    ));
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn bench_extraction_throughput() -> TestResult {
    if !p4kx_testkit::bench_enabled() {
        return Ok(());
    }
    let archive = open()?;
    let selected: Vec<&Entry> = Filter::new(EXTRACT_FILTER).select(&archive);
    let bytes: u64 = selected.iter().map(|entry| entry.uncompressed_size()).sum();
    report(&format!(
        "BENCH extraction set: {} Entries, {} MiB",
        selected.len(),
        bytes >> 20
    ));
    for label in ["first run", "second run, fresh folder"] {
        let target = tempfile::tempdir()?;
        let (done, elapsed) = bench_once(&format!("extract {label}"), || {
            extract(
                &archive,
                &selected,
                target.path(),
                &ExtractOptions::default(),
            )
        });
        report(&format!(
            "BENCH extract {label}: {} MiB/s, complete {}",
            mib_per_second(bytes, elapsed),
            done.is_complete()
        ));
        if label == "first run" {
            bench_once("extract again, every file exists (Skip)", || {
                extract(
                    &archive,
                    &selected,
                    target.path(),
                    &ExtractOptions::default(),
                )
            });
        }
    }
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn bench_extraction_threads() -> TestResult {
    if !p4kx_testkit::bench_enabled() {
        return Ok(());
    }
    let archive = open()?;
    let selected: Vec<&Entry> = Filter::new("*.mtl").select(&archive);
    let bytes: u64 = selected.iter().map(|entry| entry.uncompressed_size()).sum();
    for threads in [1, 2, 4, 8, 0] {
        let target = tempfile::tempdir()?;
        let options = ExtractOptions {
            threads: NonZeroUsize::new(threads),
            ..ExtractOptions::default()
        };
        let (_, elapsed) = bench_once(
            &format!("extract {} mtl Entries, threads {threads}", selected.len()),
            || extract(&archive, &selected, target.path(), &options),
        );
        report(&format!(
            "BENCH extract threads {threads}: {} MiB/s",
            mib_per_second(bytes, elapsed)
        ));
    }
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn bench_verify() -> TestResult {
    if !p4kx_testkit::bench_enabled() {
        return Ok(());
    }
    let archive = open()?;
    let selected: Vec<&Entry> = Filter::new(EXTRACT_FILTER).select(&archive);
    let bytes: u64 = selected.iter().map(|entry| entry.uncompressed_size()).sum();
    let timing = bench(
        &format!("verify {} Entries, {} MiB", selected.len(), bytes >> 20),
        3,
        || verify(&archive, &selected, &VerifyOptions::default()),
    );
    report(&format!(
        "BENCH verify: {} MiB/s",
        mib_per_second(bytes, timing.median())
    ));
    Ok(())
}
