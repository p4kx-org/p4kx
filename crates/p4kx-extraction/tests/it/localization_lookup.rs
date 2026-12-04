// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    FieldPath, Language, LocalizationLookupError, LocalizationLookupIndex, LocalizationSet, Lookup,
    ProvenanceMode,
};
use p4kx_testkit::{ArchiveBuilder, GlobalIniBuilder, TestEntry};
use serde_json::Value;

use super::{TestResult, open};

fn languages() -> Result<LocalizationSet, Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let archive = open(
        dir.path(),
        &ArchiveBuilder::new()
            .entry(TestEntry::stored(
                Language::English.global_ini_path(),
                GlobalIniBuilder::new()
                    .text("shared", "plain")
                    .text("english", "first\\nsecond")
                    .build(),
            ))
            .entry(
                TestEntry::stored(
                    Language::German.global_ini_path(),
                    GlobalIniBuilder::new()
                        .text("shared", "translated")
                        .text("german", "fallback")
                        .build(),
                )
                .encrypted(),
            ),
    )?;
    let set = LocalizationSet::read(&archive, &[Language::English, Language::German])?;
    Ok(set)
}

#[test]
fn lookups_bind_only_consulted_languages_and_keep_cli_statuses() -> TestResult {
    let set = languages()?;
    let index = set.lookup_index()?;
    for (key, preferred, status, encrypted) in [
        ("shared", Language::English, "found", false),
        ("@ENGLISH", Language::German, "fallback", true),
        ("german", Language::English, "fallback", true),
        ("missing", Language::English, "missing", true),
        ("@LOC_EMPTY", Language::German, "placeholder", false),
    ] {
        let fallback = Some(if preferred == Language::English {
            Language::German
        } else {
            Language::English
        });
        check_lookup(&index, key, preferred, fallback, status, encrypted)?;
    }
    let detailed = index.lookup_with_provenance_mode(
        "@ENGLISH",
        Language::German,
        Some(Language::English),
        ProvenanceMode::Full,
    )?;
    let json = serde_json::to_value(&detailed)?;
    assert_eq!(
        detailed.lookup.text(),
        Some("first\\nsecond"),
        "raw text remains escaped"
    );
    assert_eq!(
        json.get("text"),
        Some(&Value::from("first\nsecond")),
        "CLI line breaks"
    );
    assert_eq!(
        detailed.lookup.language(),
        Some(Language::English),
        "winning language"
    );
    assert!(
        detailed.inventory.use_count() > 0,
        "full lookup retains physical uses"
    );
    Ok(())
}

fn check_lookup(
    index: &LocalizationLookupIndex<'_>,
    key: &str,
    preferred: Language,
    fallback: Option<Language>,
    status: &str,
    encrypted: bool,
) -> TestResult {
    let row = index.lookup(key, preferred, fallback)?;
    assert_eq!(row.inventory.use_count(), 0, "default marker mode");
    for field in ["/text", "/status", "/text_language"] {
        let origin = row
            .field_origins
            .get(&FieldPath::parse(field)?)
            .ok_or("missing marker")?;
        assert_eq!(
            origin.contains_encrypted_source(),
            Some(encrypted),
            "{key} {field}"
        );
    }
    let json = serde_json::to_value(&row)?;
    assert_eq!(
        json.get("status"),
        Some(&Value::from(status)),
        "{key} status"
    );
    assert!(
        json.get("provenance").is_none(),
        "marker output omits the inventory"
    );
    let detailed =
        index.lookup_with_provenance_mode(key, preferred, fallback, ProvenanceMode::Full)?;
    let full = serde_json::to_value(&detailed)?;
    assert!(
        full.get("provenance").is_some(),
        "explicit physical inventory"
    );
    for field in [
        "key",
        "language",
        "fallback",
        "status",
        "text_language",
        "text",
    ] {
        assert_eq!(
            json.get(field),
            full.get(field),
            "{key} {field} survives both modes"
        );
    }
    Ok(())
}

#[test]
fn unloaded_language_is_distinct_from_a_missing_key() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = open(
        dir.path(),
        &ArchiveBuilder::new().entry(TestEntry::stored(
            Language::English.global_ini_path(),
            super::english(),
        )),
    )?;
    let set = LocalizationSet::read(&archive, &[Language::English])?;
    let index = set.lookup_index()?;
    assert!(
        matches!(
            index.lookup("absent", Language::English, None)?.lookup,
            Lookup::Missing
        ),
        "absent key in a loaded language"
    );
    assert!(
        matches!(
            index.lookup("absent", Language::English, Some(Language::German)),
            Err(LocalizationLookupError::MissingLanguage(Language::German))
        ),
        "an unloaded fallback cannot establish a missing key"
    );
    Ok(())
}
