// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ptr;

use p4kx_extraction::{CancelToken, Language};

use super::{REPLACEMENT_CHANGE, TestResult, open_fixture, open_localized_fixture, write_manifest};
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use crate::texts::QueryLocalization;

fn check_lookup(parsed: &ParsedCatalogQueries<'_>) -> Result<(), CatalogError> {
    parsed.project(None, |archive, entry, _| {
        let selection = parsed.languages();
        let prepared = entry.localization(archive, selection)?;
        let QueryLocalization::Prepared(original) = &prepared else {
            panic!("the selected language index must be reused");
        };
        let local = prepared.parse()?;
        let initial = original.summary();
        assert_eq!(local.summary(), initial);
        let source = original
            .lookup_forms(Language::English, "@fixture")
            .expect("English key");
        let value = local
            .project(Language::English, "@fixture")
            .expect("English translation");
        assert_eq!(value.display, "Example");
        assert!(ptr::eq(value.source, source.source));
        assert!(local.project(Language::French, "@fixture").is_none());
        assert_eq!(original.summary(), initial, "independent lookup counters");
        let summary = local.summary();
        let english = summary
            .iter()
            .find(|row| row.language == Language::English)
            .expect("English");
        assert_eq!(english.resolved, 1);
        assert!(matches!(
            entry.localization(archive, &[])?,
            QueryLocalization::Local(_)
        ));
        assert!(matches!(
            entry.localization(archive, &[Language::German]),
            Err(CatalogError::LoadTexts(_))
        ));
        Ok(())
    })
}

#[test]
fn scoped_queries_share_only_the_selected_index() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = open_fixture(folder.path())?;
    let languages = [Language::French, Language::English, Language::English];
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&languages),
        None,
    )?;
    session.with_localized_queries(None, |parsed| -> Result<(), CatalogError> {
        let (first, second) = rayon::join(|| check_lookup(parsed), || check_lookup(parsed));
        first?;
        second?;
        session.with_localized_queries(None, |nested| {
            assert!(!ptr::eq(
                parsed.localization.expect("outer scope"),
                nested.localization.expect("nested scope"),
            ));
            check_lookup(nested)
        })?;
        check_lookup(parsed)
    })?;
    let ordinary = session.parsed(None)?;
    assert!(ordinary.localization.is_none());
    ordinary.project(None, |archive, entry, _| {
        assert!(matches!(
            entry.localization(archive, ordinary.languages())?,
            QueryLocalization::Local(_)
        ));
        Ok(())
    })?;
    Ok(())
}

#[test]
fn each_query_reports_lossy_text_and_skipped_lines() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = open_localized_fixture(folder.path(), b"broken\nfixture=Ex\xffmple\n")?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
    )?;
    let notes = |parsed: &ParsedCatalogQueries<'_>| {
        parsed.project(None, |archive, entry, _| {
            let input = entry.localization(archive, parsed.languages())?;
            Ok(input.parse()?.into_notes())
        })
    };
    let expected = notes(&session.parsed(None)?)?;
    assert_eq!(expected.len(), 1);
    assert!(expected[0].is_lossy());
    assert_eq!(expected[0].skipped(), 1);
    session.with_localized_queries(None, |parsed| {
        assert_eq!(notes(parsed)?, expected);
        assert_eq!(notes(parsed)?, expected);
        Ok::<_, CatalogError>(())
    })?;
    Ok(())
}

#[test]
fn preparing_languages_preserves_input_errors_and_lazy_defaults() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = open_fixture(folder.path())?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::German]),
        None,
    )?;
    let cancel = CancelToken::new();
    cancel.cancel();
    let fail = |_: &ParsedCatalogQueries<'_>| -> Result<(), CatalogError> {
        panic!("no callback on preparation failure")
    };
    assert!(matches!(
        session.with_localized_queries(Some(&cancel), fail),
        Err(CatalogError::Cancelled)
    ));
    assert!(matches!(
        session.with_localized_queries(None, fail),
        Err(CatalogError::LoadTexts(_))
    ));
    session
        .parsed(None)?
        .with_manufacturer_names(CatalogRecordSelection::All, None, |result| {
            assert!(result.rows.is_empty());
            assert_eq!(result.available_languages, Vec::<Language>::new());
        })?;
    Ok(())
}

#[test]
fn scoped_cancellation_guards_each_read_independently() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = open_fixture(folder.path())?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
    )?;
    let outer = CancelToken::new();
    let inner = CancelToken::new();
    let stopped = CancelToken::new();
    stopped.cancel();
    let result = session.with_localized_queries(Some(&outer), |parsed| {
        let all = CatalogRecordSelection::All;
        let cancelled =
            parsed.with_manufacturer_names(all, Some(&stopped), |_| panic!("cancelled read ran"));
        assert!(matches!(cancelled, Err(CatalogError::Cancelled)));
        let during_read = parsed.with_manufacturer_names(all, None, |_| outer.cancel());
        assert!(matches!(during_read, Err(CatalogError::Cancelled)));
        for token in [None, Some(&inner)] {
            let after = parsed.with_manufacturer_names(all, token, |_| {
                panic!("read ran after scope cancellation")
            });
            assert!(matches!(after, Err(CatalogError::Cancelled)));
        }
        Ok::<_, CatalogError>(())
    });
    assert!(matches!(result, Err(CatalogError::Cancelled)));
    assert!(!inner.is_cancelled());
    session.parsed(None)?.with_manufacturer_names(
        CatalogRecordSelection::All,
        Some(&inner),
        |_| (),
    )?;
    Ok(())
}

#[test]
fn localized_scope_checks_callback_failure_cancellation_and_archive_changes() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = open_fixture(folder.path())?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
    )?;
    let error =
        session.with_localized_queries(None, |_| Err::<(), _>(CatalogError::SourceOriginMismatch));
    assert!(matches!(error, Err(CatalogError::SourceOriginMismatch)));
    let cancel = CancelToken::new();
    let cancelled = session.with_localized_queries(Some(&cancel), |_| {
        cancel.cancel();
        Ok::<_, CatalogError>(())
    });
    assert!(matches!(cancelled, Err(CatalogError::Cancelled)));
    let mut updated = Ok(());
    let changed = session.with_localized_queries(None, |_| {
        updated = write_manifest(folder.path(), REPLACEMENT_CHANGE);
        Ok::<_, CatalogError>(())
    });
    updated?;
    assert!(matches!(changed, Err(CatalogError::ArchiveChanged(_))));
    Ok(())
}
