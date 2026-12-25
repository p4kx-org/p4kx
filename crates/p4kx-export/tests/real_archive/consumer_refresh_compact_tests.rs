// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fmt::Debug;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::CatalogRecordCoverage;
use p4kx_extraction::{Archive, ArchiveChanged, ArchiveWatch, CancelToken};
use p4kx_testkit::{ArchiveBuilder, TestEntry};

use super::config::{Access, Plan};
use super::table::Kind;
use super::{
    Digest, Generation, Group, Pass, Retention, Routes, Run, SlotCounts, Store, Table, TestResult,
    Timeline, WINDOW, receipt,
};

#[path = "compact_cleanup_tests.rs"]
mod cleanup;

fn snapshot_digest(snapshot: &impl Debug) -> TestResult<Digest> {
    let mut digest = Digest::default();
    super::snapshot_frame(&mut digest, snapshot)?;
    Ok(digest)
}

#[test]
fn compact_receipt_checks_record_identity_and_exclusions() -> TestResult {
    let mut coverage = CatalogRecordCoverage::default();
    coverage.incomplete_fields.push(12);
    let initial = snapshot_digest(&coverage)?.finish()?;
    coverage.incomplete_fields = vec![37];
    let other = snapshot_digest(&coverage)?.finish()?;
    assert_ne!(initial, other, "different incomplete Records");
    coverage.skipped_leftovers = 1;
    assert_ne!(
        other,
        snapshot_digest(&coverage)?.finish()?,
        "excluded Records"
    );
    Ok(())
}

fn group(name: &'static str) -> TestResult<Routes> {
    let mut routes = Routes::default();
    routes.record(name, 1, Digest::default(), Instant::now())?;
    Ok(routes)
}

#[test]
fn compact_plans_preserve_order_and_keep_the_last_success() -> TestResult {
    let input = fixture()?;
    let mut reference = None;
    for plan in [Plan::Serial, Plan::Staged, Plan::Overlap] {
        let store = input.scratch.candidate()?;
        let path = store.path().join("compact.sha256");
        let token = CancelToken::default();
        let collect = || {
            plan.run(
                &Timeline::default(),
                || group("index"),
                || group("contracts"),
                || group("slots"),
                || group("extras"),
            )
        };
        let digest = super::publish(
            &store,
            reference.as_deref(),
            &token,
            Digest::default(),
            collect,
        )?;
        let saved = reference.get_or_insert(digest);
        let failure = super::publish(&store, None, &token, Digest::default(), || {
            plan.run(
                &Timeline::default(),
                || group("index"),
                || Err("failed contract read".into()),
                || group("slots"),
                || group("extras"),
            )
        });
        assert!(
            matches!(failure, Err(error) if error.to_string() == "failed contract read"),
            "{plan:?} propagates failure"
        );
        receipt::verify_cache(&path, saved)?;
        assert!(
            super::publish(&store, Some("mismatch"), &token, Digest::default(), collect).is_err(),
            "{plan:?} rejects a different serial receipt"
        );
        receipt::verify_cache(&path, saved)?;
        let cancelled = super::publish(&store, None, &token, Digest::default(), || {
            plan.run(
                &Timeline::default(),
                || group("index"),
                || group("contracts"),
                || {
                    token.cancel();
                    group("partial")
                },
                || group("extras"),
            )
        });
        assert_cancelled(cancelled);
        receipt::verify_cache(&path, saved)?;
    }
    Ok(())
}

struct Fixture {
    scratch: Store,
    archive: PathBuf,
    _folder: tempfile::TempDir,
}

fn fixture() -> TestResult<Fixture> {
    let folder = tempfile::tempdir()?;
    let input = folder.path().join("game");
    fs::create_dir(&input)?;
    fs::create_dir(input.join("Bin64"))?;
    let archive = input.join("Data.p4k");
    fs::write(&archive, b"source")?;
    let output = folder.path().join("scratch");
    fs::create_dir(&output)?;
    let scratch = Store::try_new(&output, &archive, &CancelToken::default())?;
    Ok(Fixture {
        scratch,
        archive,
        _folder: folder,
    })
}

fn assert_cancelled<T>(result: TestResult<T>) {
    assert!(
        matches!(result, Err(error) if matches!(error.downcast_ref::<CatalogError>(), Some(CatalogError::Cancelled))),
        "preserve typed cancellation"
    );
}

fn sample(
    root: &Store,
    pass: Pass,
    timeline: &Timeline,
    expected: Option<&str>,
) -> TestResult<Generation> {
    let run = Run {
        pass,
        root,
        timeline,
        seed: None,
    };
    let mut group = Group::default();
    for kind in Kind::ORDER {
        let mut route = run.route(kind)?;
        let mut verified = 0;
        for ordinal in 0..=WINDOW {
            route.callback(
                || Ok(()),
                |digest| {
                    verified += 1;
                    digest.frame(&ordinal)
                },
                |writer| writer.row(&(ordinal, "name\nline", Option::<usize>::None)),
            )?;
        }
        route.finish(&mut group, WINDOW + 1, |_| Ok(()))?;
        assert_eq!(
            verified,
            if pass.verifies() { WINDOW + 1 } else { 0 },
            "debug pass selection"
        );
        assert_eq!(
            matches!(group.tables.last(), Some(Table::Ready(_))),
            pass.early(),
            "only early completion seals the table before joining"
        );
    }
    Generation::finish(
        root,
        group.tables,
        SlotCounts::default(),
        timeline,
        Digest::default(),
        expected,
    )
}

#[test]
fn compact_generation_matches_serial_bytes_and_rejects_damage() -> TestResult {
    let input = fixture()?;
    let timeline = Timeline::default();
    let store = input.scratch.candidate()?;
    let serial = sample(&store, Pass::Verify, &timeline, None)?;
    for pass in [Pass::VerifyEarly, Pass::Deferred, Pass::Early] {
        let root = input.scratch.candidate()?;
        let actual = sample(&root, pass, &timeline, Some(&serial.digest))?;
        actual.publish(&root, &timeline, || Ok(()))?;
        let reopened = Generation::load(&root, Digest::default(), &serial.digest)?;
        reopened.reuse(&root)?;
        fs::write(root.path().join(Kind::Slots.name()), b"truncated")?;
        assert!(reopened.reuse(&root).is_err(), "reject a corrupted table");
    }
    let root = input.scratch.candidate()?;
    assert!(
        sample(&root, Pass::Early, &timeline, Some("mismatch")).is_err(),
        "reject tables that differ from serial"
    );
    Ok(())
}

#[test]
fn compact_last_generation_survives_replacement_and_cancellation() -> TestResult {
    let input = fixture()?;
    let watch = ArchiveWatch::of_file(&input.archive)?;
    let timeline = Timeline::default();
    let store = input.scratch.candidate()?;
    let saved = sample(&store, Pass::Verify, &timeline, None)?;
    saved.publish(&store, &timeline, || Ok(()))?;
    let mut path = PathBuf::new();
    let cancel = CancelToken::default();
    let active = Store::try_new(input.scratch.path(), &input.archive, &cancel)?;
    let result = active.with_candidate(|root| {
        path = root.path().to_owned();
        let next = sample(root, Pass::Early, &timeline, Some(&saved.digest))?;
        let replaced = next.publish(root, &timeline, || {
            fs::rename(&input.archive, input.archive.with_extension("previous"))?;
            fs::write(&input.archive, b"replacement")?;
            watch.check()?;
            Ok(())
        });
        assert!(
            matches!(&replaced, Err(error) if error.is::<ArchiveChanged>()),
            "archive changed before publication, got {replaced:?}"
        );
        let cancelled = next.publish(root, &timeline, || {
            cancel.cancel();
            super::refresh::checkpoint(Some(&cancel))
        });
        assert!(
            !root.path().join("current.json").try_exists()?,
            "no failed publication"
        );
        cancelled?;
        Ok(Retention::Seed)
    });
    assert_cancelled(result);
    assert!(!path.try_exists()?, "discard failed private generation");
    Generation::load(&store, Digest::default(), &saved.digest)?.reuse(&store)
}

#[test]
fn compact_seed_confines_reads_and_binds_archive_identity() -> TestResult {
    let input = fixture()?;
    let installation = input.archive.parent().ok_or("installation")?;
    assert!(
        Store::try_new(installation, &input.archive, &CancelToken::default()).is_err(),
        "installation must be refused before staging"
    );
    assert!(
        input.scratch.seed("../game").is_err(),
        "reject paths as seed names"
    );
    let timeline = Timeline::default();
    let store = input.scratch.candidate()?;
    let seed = sample(&store, Pass::Verify, &timeline, None)?;
    seed.publish(&store, &timeline, || Ok(()))?;
    assert!(
        seed.publish(&store, &timeline, || Ok(())).is_err(),
        "refuse to overwrite a published manifest"
    );
    let name = store
        .path()
        .file_name()
        .and_then(|part| part.to_str())
        .ok_or("seed name")?;
    let previous = input.scratch.seed(name)?;
    let mut wrong = Digest::default();
    wrong.frame(&"other input")?;
    assert!(
        Generation::load(&previous, wrong, &seed.digest).is_err(),
        "reject stale seed"
    );
    Generation::load(&previous, Digest::default(), &seed.digest)?.reuse(&previous)
}

#[test]
fn compact_cached_mining_stays_buffered_until_finish_and_rejects_damage() -> TestResult {
    let input = fixture()?;
    let timeline = Timeline::default();
    let previous = input.scratch.candidate()?;
    let current = sample(&previous, Pass::Verify, &timeline, None)?;
    let target = input.scratch.candidate()?;
    let mining = previous.path().join(Kind::MiningLocations.name());
    let output = target.path().join(Kind::MiningLocations.name());
    let mut bytes = fs::read(&mining)?;
    let pending = current.mining(&previous, &target)?;
    assert_eq!(
        fs::metadata(&output)?.len(),
        0,
        "the short cached table must still be buffered before flushSync"
    );
    pending.finish(&target, &timeline)?;
    assert_eq!(fs::read(output)?, bytes, "finish writes the entire table");
    *bytes.first_mut().ok_or("empty mining fixture")? ^= 1;
    fs::write(&mining, bytes)?;
    let target = input.scratch.candidate()?;
    assert!(
        current.mining(&previous, &target).is_err(),
        "reject changed bytes at the expected length"
    );
    fs::write(&mining, b"bad")?;
    let target = input.scratch.candidate()?;
    assert!(
        current.mining(&previous, &target).is_err(),
        "reject truncated mining data"
    );
    fs::remove_file(mining)?;
    let target = input.scratch.candidate()?;
    assert!(
        current.mining(&previous, &target).is_err(),
        "missing mining data must fail"
    );
    Ok(())
}

#[test]
fn compact_seed_requires_verified_access_and_the_same_build() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/sample.bin", b"sample".to_vec()).encrypted())
        .write_to(&path)?;
    let open = |branch, version| -> TestResult<Archive> {
        p4kx_testkit::write_build_manifest(folder.path(), branch, version, "1", "build")?;
        Ok(Archive::open(&path)?)
    };
    let archive = open("main", "1.0")?;
    let original = Access::Default.seed_binding(&archive)?.finish()?;
    assert!(
        Access::Configured.seed_binding(&archive).is_err(),
        "reject unchecked access"
    );
    archive.set_key(p4kx_testkit::other_test_key());
    assert!(
        Access::Configured.seed_binding(&archive).is_err(),
        "reject the wrong configured key"
    );
    archive.set_key(p4kx_testkit::test_key());
    let configured = Access::Configured.seed_binding(&archive)?.finish()?;
    assert_ne!(
        original, configured,
        "access modes have distinct identities"
    );
    for (branch, version) in [("test", "1.0"), ("main", "1.1")] {
        let changed = Access::Default.binding(&open(branch, version)?)?.finish()?;
        assert_ne!(original, changed, "bind the branch and version");
    }
    Ok(())
}
