// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    GameTextRef, ReputationSnapshot, ResourceNumber, ScopeStandingMap, StandingDefinition,
    StandingPresentation, StandingProgression,
};

use p4kx_export::mining_locations::ResourceFloat32;
use p4kx_extraction::{SourceEncryptionState, SourceUseRole};
use serde_json::Value;

use super::{TestResult, check_origin};
use crate::commodity_v3_fixture::guid;
use crate::reputation_fixture::{STANDING_HIGH, STANDING_LOW};
use crate::sdk_fixture_catalogs::FixtureCatalogs;

pub(crate) fn check_scope_progression(
    snapshot: &ReputationSnapshot<'_>,
    catalogs: &FixtureCatalogs,
) -> TestResult {
    let scopes = snapshot.scopes.as_ref().ok_or("scope table")?;
    let [scope] = scopes.rows.as_slice() else {
        return Err("one original scope".into());
    };
    let map: &ScopeStandingMap<'_> = scope
        .standing_map()
        .value()
        .ok_or("original standing map")?;
    assert!(
        matches!(map.reputation_ceiling().value(), Some(ResourceNumber::Int64 { value }) if value.get() == 9_007_199_254_740_993),
        "the ceiling stays exact beyond binary64 integer precision"
    );
    assert!(
        matches!(map.initial_reputation().value(), Some(ResourceNumber::Int64 { value }) if value.get() == 0),
        "zero is a present original value"
    );
    check_origin(map.reputation_ceiling(), Some(true));
    for root in map.authored_fields().roots() {
        assert!(
            map.authored_fields().value(root.value()).is_some(),
            "standing-map extras keep owner-local references"
        );
    }
    let standings = snapshot.standings.as_ref().ok_or("standing table")?;
    for (id, bits, gated) in [
        (STANDING_LOW, (-0.0_f32).to_bits(), false),
        (STANDING_HIGH, 24.5_f32.to_bits(), true),
    ] {
        let wanted = guid(id).parse()?;
        let standing = standings
            .rows
            .iter()
            .find(|row| row.source().guid().value() == Some(&wanted))
            .ok_or("original standing")?;
        check_standing(snapshot, standing, bits, gated, catalogs)?;
    }
    Ok(())
}

fn check_standing(
    snapshot: &ReputationSnapshot<'_>,
    standing: &StandingDefinition<'_>,
    bits: u32,
    gated: bool,
    catalogs: &FixtureCatalogs,
) -> TestResult {
    let progression: &StandingProgression = standing.progression();
    let presentation: &StandingPresentation<'_> = standing.presentation();
    assert_eq!(
        progression
            .drift_time_hours()
            .value()
            .map(ResourceFloat32::raw_bits),
        Some(bits),
        "the original source Single remains hours, including signed zero"
    );
    assert_eq!(
        progression.gated().value(),
        Some(&gated),
        "the original gate flag keeps false and true distinct"
    );
    assert!(
        matches!(progression.drift_reputation().value(), Some(ResourceNumber::Int64 { value }) if value.get() == -5),
        "negative drift remains the original signed integer"
    );
    check_origin(progression.drift_time_hours(), Some(true));
    let reference = presentation
        .perk_description()
        .value()
        .ok_or("protected perk reference")?;
    let text = snapshot
        .game_text(reference)
        .ok_or("same-domain perk text")?;
    let translated = text
        .translations()
        .value()
        .and_then(|rows| rows.get("en"))
        .ok_or("original English perk text")?;
    check_origin(&translated.display_text, Some(true));
    check_mixed_translation(catalogs, reference)?;
    for field in standing.additional_fields().roots() {
        assert!(
            standing.additional_fields().value(field.value()).is_some(),
            "standing extras remain traversable in their original arena"
        );
    }
    Ok(())
}

fn check_mixed_translation(catalogs: &FixtureCatalogs, reference: &GameTextRef) -> TestResult {
    let path = "/texts/gameTexts";
    let rows = catalogs
        .full
        .pointer(path)
        .and_then(Value::as_array)
        .ok_or("Full protected text rows")?;
    let position = rows
        .iter()
        .position(|row| {
            row.pointer("/id/value").and_then(Value::as_str) == Some(reference.as_str())
        })
        .ok_or("the Full producer retains the selected protected perk")?;
    let uses = catalogs.contributors(&format!(
        "{path}/{position}/translations/value/en/displayText"
    ))?;
    let plain_payload = uses.iter().any(|used| {
        used.role() == SourceUseRole::Payload
            && used.effective_encryption() == SourceEncryptionState::Unencrypted
    });
    let encrypted_selector = uses.iter().any(|used| {
        used.role() == SourceUseRole::Selector
            && used.effective_encryption() == SourceEncryptionState::Encrypted
    });
    assert!(
        plain_payload && encrypted_selector,
        "the Full translation retains the distinct locale payload and authored selector"
    );
    Ok(())
}
