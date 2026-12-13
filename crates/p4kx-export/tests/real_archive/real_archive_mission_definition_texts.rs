// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_export::catalog_queries::mission_definitions::{
    MissionDefinitionSnapshot, MissionItemDefinition,
};
use p4kx_export::catalog_queries::{CanonicalText, GameTextRef};
use p4kx_extraction::Language;

use super::{Family, TestResult};

pub(super) fn require_no_locales(snapshot: &MissionDefinitionSnapshot<'_>) -> TestResult {
    if !snapshot.available_languages.is_empty() || !snapshot.game_texts.is_empty() {
        return Err("nonlocalized mission definitions retained localized output".into());
    }
    Ok(())
}

pub(super) fn require_item_text_closure(
    snapshot: &MissionDefinitionSnapshot<'_>,
    rows: &[MissionItemDefinition<'_>],
) -> TestResult {
    let references = rows
        .iter()
        .filter_map(|row| row.string_variants().value()?.variants().value())
        .flatten()
        .filter_map(|variant| variant.value()?.string().value())
        .map(GameTextRef::as_str);
    require_protected_text_closure(
        Family::Items.path(),
        &snapshot.requested_languages,
        &snapshot.available_languages,
        references,
        &snapshot.game_texts,
    )
}

pub(super) fn require_protected_text_closure<'rows>(
    path: &str,
    requested: &[Language],
    available: &[Language],
    references: impl Iterator<Item = &'rows str>,
    texts: &[CanonicalText<'_, GameTextRef>],
) -> TestResult {
    if requested.is_empty()
        || available
            .iter()
            .any(|language| !requested.contains(language))
    {
        return Err(format!("{path}: expected the Normal locale policy").into());
    }
    let selected: HashSet<_> = references.collect();
    let mut returned = HashSet::new();
    for text in texts {
        let id = text
            .id()
            .value()
            .ok_or("missing protected mission text identity")?;
        if text.key().value().is_none() || !returned.insert(id.as_str()) {
            return Err(format!("{path}: missing or duplicate protected text declaration").into());
        }
    }
    if selected != returned {
        return Err(format!("{path}: selected references and protected texts do not close").into());
    }
    Ok(())
}
