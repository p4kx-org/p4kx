// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::ResourceTypeSnapshot;
use p4kx_extraction::Language;
use serde_json::Value;

use crate::canonical_header::json::canonical_value;
use crate::commodity_v3_fixture::{self as common, TestResult};

pub(super) fn verify_resource_texts(
    snapshot: &ResourceTypeSnapshot<'_>,
    catalog: &Value,
    expected: Option<bool>,
) -> TestResult {
    let row = snapshot.rows().first().ok_or("resource row")?;
    let name = snapshot
        .public_name(row.name().value().ok_or("public name identity")?)
        .ok_or("public name row")?;
    let description = snapshot
        .game_text(row.description().value().ok_or("protected identity")?)
        .ok_or("protected row")?;
    assert_eq!(
        name.key().value().copied(),
        Some("@fixture_resource_name"),
        "Names retain their public source key"
    );
    assert_eq!(
        description.key().value().copied(),
        Some("@fixture_resource_description"),
        "Descriptions retain their protected source key"
    );
    assert_eq!(
        name.key().origin().contains_encrypted_source(),
        expected,
        "The key retains its original encryption state"
    );
    let translations = name.translations().value().ok_or("name translations")?;
    let english = translations.get("en").ok_or("English name")?;
    let german = translations.get("de").ok_or("German name")?;
    assert_eq!(
        english.source_text.origin().contains_encrypted_source(),
        Some(true),
        "Encrypted English contributes to translated text"
    );
    assert_eq!(
        german.source_text.origin().contains_encrypted_source(),
        expected,
        "German retains the original key contribution"
    );
    assert_eq!(
        snapshot.available_languages(),
        [Language::English, Language::German],
        "Only present requested locales are opened"
    );
    for (domain, reference, actual) in [
        (
            "publicNames",
            canonical_value(name.id().value().ok_or("public name ID")?)?,
            canonical_value(name)?,
        ),
        (
            "gameTexts",
            canonical_value(description.id().value().ok_or("protected text ID")?)?,
            canonical_value(description)?,
        ),
    ] {
        assert_eq!(
            &actual,
            common::text_row(catalog, domain, &reference)?,
            "canonical localized row"
        );
    }
    Ok(())
}
