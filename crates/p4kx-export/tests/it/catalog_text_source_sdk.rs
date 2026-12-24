// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::localization::{SourceIniEncoding, with_language_sources};
use p4kx_export::catalog_queries::{ArchiveValuesOnly, CatalogLanguageSelection};
use p4kx_export::{CatalogError, CatalogOptions, build_catalog};
use p4kx_extraction::{
    Archive, CancelToken, EvidenceMode, EvidenceStatus, Language, ProvenanceMode, SourceValueState,
};
use p4kx_testkit::{ArchiveBuilder, TestEntry, test_key};
use serde_json::{Value, json};

use super::{TestResult, database, english};
use crate::health_origin_assertions as proof;
use crate::text_forms_fixture::{self, Origin};

#[test]
fn language_source_markers_match_the_full_catalog_for_empty_and_absent_locales() -> TestResult {
    let (_directory, archive) = fixture(Some(database()))?;
    let catalog: Value = serde_json::from_slice(
        build_catalog(
            &archive,
            CatalogOptions::new(UNIX_EPOCH).with_full_provenance(),
        )?
        .json(),
    )?;
    proof::closure(&catalog)?;
    let mut expected = proof::at(&catalog, "/texts/languageSources")?.clone();
    crate::marker_projection::project_full_value(&mut expected)?;
    with_language_sources(
        &archive,
        CatalogLanguageSelection::AllAvailable,
        None,
        |snapshot| -> TestResult {
            assert_eq!(snapshot.sources.len(), Language::ALL.len());
            assert_eq!(
                snapshot.source_inventory.provenance_mode(),
                ProvenanceMode::MarkersOnly
            );
            assert_eq!(snapshot.source_inventory.iter_sources().len(), 0);
            assert_eq!(snapshot.source_inventory.iter_uses().len(), 0);
            let actual = serde_json::to_value(snapshot.sources)?;
            assert_eq!(actual, expected);
            for (code, state, marker) in [
                ("en", "present", Some(true)),
                ("de", "present", Some(false)),
                ("ja", "present", None),
                ("it", "present", Some(false)),
                ("fr", "absent", Some(false)),
            ] {
                assert_eq!(actual[code]["state"], state);
                assert_eq!(
                    actual[code].get("containsEncryptedSource"),
                    Some(&json!(marker))
                );
            }
            assert_eq!(
                actual.pointer("/it/value/skippedMalformedLines/value"),
                Some(&json!(0)),
                "an empty physical locale is present and skips no lines"
            );
            Ok(())
        },
    )??;
    Ok(())
}

#[test]
fn language_source_sdk_leaves_unrequested_payloads_outside_scope() -> TestResult {
    let (_directory, archive) = fixture(None)?;
    let requested = [Language::German, Language::French, Language::German];
    with_language_sources(
        &archive,
        CatalogLanguageSelection::Selected(&requested),
        None,
        |snapshot| -> TestResult {
            assert_eq!(
                snapshot.sources.keys().copied().collect::<Vec<_>>(),
                [Language::German.code(), Language::French.code()]
            );
            let german = snapshot.sources["de"].value().ok_or("German source row")?;
            assert_eq!(
                german.path().value().copied(),
                Some(Language::German.global_ini_path())
            );
            assert_eq!(german.encoding().value(), Some(&SourceIniEncoding::Utf8Bom));
            assert_eq!(german.lossy_decoding().value(), Some(&false));
            assert_eq!(german.skipped_malformed_lines().value(), Some(&1));
            assert_eq!(
                german.encoding().origin().contains_encrypted_source(),
                Some(false)
            );
            let french = &snapshot.sources["fr"];
            assert_eq!(french.state(), SourceValueState::Absent);
            assert!(french.origin().source_set_complete());
            assert_eq!(snapshot.source_inventory.iter_sources().len(), 0);
            assert_eq!(snapshot.source_inventory.iter_uses().len(), 0);
            Ok(())
        },
    )??;
    assert!(
        with_language_sources(
            &archive,
            CatalogLanguageSelection::AllAvailable,
            None,
            |_| ()
        )
        .is_err(),
        "an explicitly requested encrypted input needs the key"
    );
    Ok(())
}

#[test]
fn language_source_sdk_rechecks_cancellation_after_the_consumer() -> TestResult {
    let (_directory, archive) = fixture(None)?;
    let cancel = CancelToken::new();
    let outcome = with_language_sources(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::German]),
        Some(&cancel),
        |_| cancel.cancel(),
    );
    assert!(matches!(outcome, Err(CatalogError::Cancelled)));
    Ok(())
}

#[test]
fn language_values_keep_present_missing_and_malformed_sources() -> TestResult {
    let (_directory, archive) = fixture(None)?;
    let requested = [Language::German, Language::French, Language::German];
    let choice = CatalogLanguageSelection::Selected(&requested);
    let view = ArchiveValuesOnly::new(&archive);
    let (checked, notes) = with_language_sources(&archive, choice, None, |report| {
        (serde_json::to_value(report.sources), report.notes)
    })?;
    let checked = checked?;
    view.with_language_sources(choice, None, |report| -> TestResult {
        assert!(
            matches!(report.evidence, EvidenceStatus::Unassessed),
            "unassessed selection"
        );
        assert_eq!(
            report.sources.len(),
            checked.as_object().ok_or("source map")?.len(),
            "same languages"
        );
        assert_eq!(report.notes, notes, "same decoding notes");
        let [note] = report.notes.as_slice() else {
            return Err("expected one malformed line note".into());
        };
        assert_eq!(note.skipped(), 1, "skipped line count");
        let german = report.sources.get("de").ok_or("missing German")?;
        let source = german.value().ok_or("missing German payload")?;
        let french = report.sources.get("fr").ok_or("missing French row")?;
        assert_eq!(french.state(), SourceValueState::Absent, "absent locale");
        let actual = serde_json::to_value(source)?;
        for (field, cell) in actual.as_object().ok_or("German fields")? {
            assert_eq!(
                cell.get("value"),
                checked.pointer(&format!("/de/value/{field}/value")),
                "original {field}"
            );
        }
        for origin in [
            german.origin(),
            source.path().origin(),
            source.encoding().origin(),
            source.lossy_decoding().origin(),
            source.skipped_malformed_lines().origin(),
            french.origin(),
        ] {
            assert_eq!(
                origin.evidence_mode(),
                EvidenceMode::ValuesOnly,
                "field mode"
            );
        }
        Ok(())
    })??;
    Ok(())
}

#[test]
fn language_values_require_verified_payloads_and_check_callback_cancellation() -> TestResult {
    let (_directory, archive) = fixture(None)?;
    let view = ArchiveValuesOnly::new(&archive);
    assert!(
        view.with_language_sources(CatalogLanguageSelection::AllAvailable, None, |_| ())
            .is_err(),
        "encrypted inputs still require the key"
    );
    let cancel = CancelToken::new();
    let result = view.with_language_sources(
        CatalogLanguageSelection::Selected(&[Language::German]),
        Some(&cancel),
        |_| cancel.cancel(),
    );
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "callback cancellation"
    );
    Ok(())
}

fn fixture(
    dataforge: Option<Vec<u8>>,
) -> Result<(tempfile::TempDir, Archive), Box<dyn std::error::Error>> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("language-sources.p4k");
    let builder = ArchiveBuilder::new()
        .entry(english().encrypted())
        .entry(TestEntry::stored(Language::Italian.global_ini_path(), b""))
        .entry(text_forms_fixture::locale(
            Language::Japanese,
            b"name=test".to_vec(),
            Origin::Unknown,
        ))
        .entry(TestEntry::stored(
            Language::German.global_ini_path(),
            b"\xef\xbb\xbfname=Deutsch\nmalformed\n",
        ));
    let key = dataforge.as_ref().map(|_| test_key());
    let builder = if let Some(bytes) = dataforge {
        builder.entry(TestEntry::stored("Data\\Game2.dcb", bytes))
    } else {
        builder
    };
    builder.write_to(&path)?;
    Ok((directory, Archive::open_with_key(&path, key)?))
}
