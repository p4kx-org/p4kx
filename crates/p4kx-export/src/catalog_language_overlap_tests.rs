// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::sync::Arc;

use p4kx_extraction::{Archive, CancelToken, DataForgeEntry, Language};
use p4kx_testkit::{ArchiveBuilder, TestEntry};

use super::{CatalogLanguageSelection, CatalogQuerySession};
use crate::CatalogError;
use crate::texts::{TextSources, Texts};

type TestResult = Result<(), Box<dyn Error>>;

#[test]
fn active_sources_are_shared_only_within_one_session_and_language_selection() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = super::tests::open_fixture(dir.path())?;
    let languages = [Language::French, Language::English, Language::English];
    let requested = CatalogLanguageSelection::Selected(&languages);
    let session = CatalogQuerySession::open(&archive, requested, None)?;
    let source = session.query_source();
    let first = source.read_languages(&archive, session.languages())?;
    let active = Arc::downgrade(&first);
    let second = source.read_languages(&archive, session.languages())?;
    assert!(Arc::ptr_eq(&first, &second), "reuse a matching live read");
    let other = CatalogQuerySession::open(&archive, requested, None)?;
    let independent = other
        .query_source()
        .read_languages(&archive, other.languages())?;
    assert!(!Arc::ptr_eq(&first, &independent), "separate session");
    let subset = source.read_languages(&archive, &[Language::English])?;
    assert!(!Arc::ptr_eq(&first, &subset), "mining language subset");
    assert!(!subset.consulted(Language::French), "subset coverage");
    let texts = Texts::parse(&second)?;
    assert_eq!(
        texts
            .lookup_forms(Language::English, "@fixture")
            .map(|text| text.source),
        Some("Example"),
        "original English"
    );
    assert!(
        texts.lookup_forms(Language::French, "@fixture").is_none(),
        "absent French has no inferred translation"
    );
    drop(texts);
    drop(first);
    drop(second);
    assert!(
        active.upgrade().is_none(),
        "session retains no decoded bytes"
    );
    Ok(())
}

#[test]
fn shared_inputs_keep_origin_registrations_and_cancellation_local() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = super::tests::open_fixture(dir.path())?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
    )?;
    let source = session.query_source();
    let read = || source.read_languages(&archive, session.languages());
    let (left, right) = rayon::join(read, read);
    let (left, right) = (left?, right?);
    assert!(Arc::ptr_eq(&left, &right), "matching concurrent readers");
    assert!(
        source
            .read_languages(&archive, &[Language::German])
            .is_err(),
        "the encrypted language still needs its Archive key"
    );
    let first = source.with_texts(&archive, &left)?;
    let second = source.with_texts(&archive, &right)?;
    let cancel = CancelToken::new();
    cancel.cancel();
    let result = session.project(Some(&cancel), |_, _| Ok(()));
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "cancelled request"
    );
    let left = first.uses.finish_with(|| Ok::<_, CatalogError>(()))?;
    let right = second.uses.finish_with(|| Ok::<_, CatalogError>(()))?;
    assert_eq!(left.source_count(), 0, "marker inventory");
    assert_eq!(right.use_count(), 0, "independent marker inventory");
    Ok(())
}

#[test]
fn parsing_the_same_malformed_language_keeps_its_notes() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(
            Language::English.global_ini_path(),
            b"broken\nfixture=Name\n",
        ))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let active = super::ActiveLanguages::new(&archive);
    let first = active.read(&[Language::English])?;
    let second = active.read(&[Language::English])?;
    let baseline = Texts::parse(&first)?;
    let candidate = Texts::parse(&second)?;
    assert!(!baseline.notes().is_empty(), "malformed line reported");
    assert_eq!(
        baseline.notes(),
        candidate.notes(),
        "each parse reports the same gaps"
    );
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn bench_catalog_language_overlap_shared() -> TestResult {
    bench_overlap(Reads::Shared)
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn bench_catalog_language_overlap_independent() -> TestResult {
    bench_overlap(Reads::Independent)
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn bench_catalog_language_overlap_serial() -> TestResult {
    bench_overlap(Reads::Serial)
}

#[derive(Clone, Copy)]
enum Reads {
    Serial,
    Independent,
    Shared,
}

fn bench_overlap(mode: Reads) -> TestResult {
    if !p4kx_testkit::bench_enabled() {
        return Ok(());
    }
    let archive = Archive::open_with_key(
        p4kx_testkit::real_archive_path()?,
        Some(p4kx_testkit::real_archive_key()?),
    )?;
    let entry = DataForgeEntry::read(&archive)?;
    let languages = [Language::English, Language::German];
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&languages),
        None,
    )?;
    let source = session.query_source();
    let read = || source.read_languages(&archive, session.languages());
    let (fresh, _) = p4kx_testkit::bench_once("catalog first language read", read);
    let fresh = fresh?;
    let active = Arc::downgrade(&fresh);
    if matches!(mode, Reads::Serial) {
        parse_once(&fresh)?;
        drop(fresh);
        let next = p4kx_testkit::bench_once("catalog next language read", read).0?;
        parse_once(&next)?;
    } else {
        let (next, _) =
            p4kx_testkit::bench_once("catalog overlapping language read", || match mode {
                Reads::Independent => {
                    TextSources::read_languages(&archive, session.languages()).map(Arc::new)
                }
                _ => read(),
            });
        let next = next?;
        assert_eq!(
            Arc::ptr_eq(&fresh, &next),
            matches!(mode, Reads::Shared),
            "input sharing"
        );
        parse_together(&fresh, &next)?;
        drop(fresh);
    }
    assert!(
        active.upgrade().is_none(),
        "no bytes retained for the following parse"
    );
    let following = read()?;
    parse_once(&following)
}

fn parse_once(input: &TextSources) -> TestResult {
    let (texts, _) = p4kx_testkit::bench_once("catalog language parse", || Texts::parse(input));
    drop(texts?);
    Ok(())
}

fn parse_together(left: &TextSources, right: &TextSources) -> TestResult {
    let (parses, _) = p4kx_testkit::bench_once("catalog two independent language parses", || {
        rayon::join(|| Texts::parse(left), || Texts::parse(right))
    });
    let (first, second) = (parses.0?, parses.1?);
    assert_eq!(first.notes(), second.notes(), "equivalent parse notes");
    Ok(())
}
