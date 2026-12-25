// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, EvidenceMode, SourceUses, SourceValueState};

use super::TestResult;
use super::fixture::{self, BASE, ComponentCohort, SELECTED};
use crate::build::original_input::test_support;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use crate::catalog_read::original::OriginalValueFact;
use crate::item::Item;
use crate::item_variant_survey::Selection;

#[test]
fn variant_values_register_the_failed_ammunition_body_only() -> TestResult {
    let uses = SourceUses::for_field_projection(EvidenceMode::ValuesOnly);
    test_support::with_field_sources(&fixture::batch_records(), uses, |input| {
        let uses = &input.origins().uses;
        let before = uses.registered_use_count()?;
        let mut selection = Selection::default();
        selection.include(SELECTED, Some(fixture::item_key(input.forge(), SELECTED)?));
        let prepared = selection.prepare(input, None)?;
        assert!(
            prepared.sets()?.is_empty(),
            "no source-use sets for an unassessed decision"
        );
        assert_eq!(
            uses.registered_use_count()?,
            before + 1,
            "only the failed ammo body requires an attempted read"
        );
        Ok(())
    })
}

#[test]
fn canonical_values_skip_field_observations_through_a_linked_magazine() -> TestResult {
    let (_folder, archive) = fixture::open_selected_group()?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let selection = CatalogRecordSelection::RecordIndex(SELECTED);
    let before = OriginalValueFact::observation_count();
    values.with_item_sources(selection, None, |result| -> TestResult {
        let [source] = result.rows.as_slice() else {
            return Err("one selected physical source".into());
        };
        assert_eq!(
            source.selection().attachment_component_ordinal().value(),
            Some(&0),
            "first physical component"
        );
        assert_eq!(
            source.playability().origin().evidence_mode(),
            EvidenceMode::ValuesOnly,
            "source projection skips assessment"
        );
        Ok(())
    })??;
    values.with_items(selection, None, |result| verify_winner(&result.rows))??;
    assert_eq!(
        OriginalValueFact::observation_count(),
        before,
        "optional observations on readable fields"
    );
    parsed.with_items(selection, None, |checked| -> TestResult {
        let [item] = checked.rows() else {
            return Err("one checked owner".into());
        };
        assert_eq!(
            item.variant_of().origin().contains_encrypted_source(),
            Some(true),
            "checked projection still sees the encrypted record"
        );
        Ok(())
    })??;
    assert!(
        OriginalValueFact::observation_count() > before,
        "checked reads still observe the original fields"
    );
    Ok(())
}

fn verify_winner(rows: &[Item<'_>]) -> TestResult {
    let [item] = rows else {
        return Err("one selected physical Item".into());
    };
    let target = item.variant_of().value().ok_or("unselected base")?;
    assert_eq!(
        target.target_record_index().value(),
        Some(&2),
        "winning peer"
    );
    assert_eq!(
        target.guid().origin().evidence_mode(),
        EvidenceMode::ValuesOnly,
        "physical target keeps its GUID without a marker"
    );
    assert!(
        item.variant_source_use_set_ref().is_none(),
        "no variant proof"
    );
    assert!(
        item.variant_failed_source_uses().is_empty(),
        "readable candidate"
    );
    Ok(())
}

#[test]
fn only_matching_broken_ammunition_blocks_the_variant() -> TestResult {
    for (cohort, expected) in BROKEN_PEERS {
        let (_folder, archive) = fixture::open_cohort(cohort)?;
        verify_decision(&archive, expected, 0)?;
    }
    Ok(())
}

const BROKEN_PEERS: [(ComponentCohort, SourceValueState); 2] = [
    (ComponentCohort::Different, SourceValueState::Present),
    (ComponentCohort::Matching, SourceValueState::Unreadable),
];

#[test]
fn nested_armor_error_blocks_only_the_matching_physical_macro_alias() -> TestResult {
    for (cohort, expected) in BROKEN_PEERS {
        let (_folder, archive) = fixture::open_armor(cohort)?;
        let attempts = usize::from(cohort == ComponentCohort::Matching);
        verify_decision(&archive, expected, attempts)?;
    }
    Ok(())
}

#[test]
fn dangling_ammunition_guid_in_a_linked_magazine_keeps_the_base_decidable() -> TestResult {
    let (_folder, archive) = fixture::open_dangling_ammo()?;
    verify_decision(&archive, SourceValueState::Present, 0)
}

fn verify_decision(
    archive: &Archive,
    expected: SourceValueState,
    attempted_fields: usize,
) -> TestResult {
    let session = CatalogQuerySession::open(archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let selection = CatalogRecordSelection::RecordIndex(SELECTED);
    parsed.with_items(selection, None, |snapshot| {
        verify_variant(snapshot.rows(), expected, EvidenceMode::Checked)
    })??;
    let before = OriginalValueFact::observation_count();
    parsed
        .values_only()
        .with_items(selection, None, |result| {
            verify_variant(&result.rows, expected, EvidenceMode::ValuesOnly)
        })??;
    assert_eq!(
        OriginalValueFact::observation_count() - before,
        attempted_fields,
        "only participating unreadable fields require an attempted read"
    );
    Ok(())
}

fn verify_variant(rows: &[Item<'_>], expected: SourceValueState, mode: EvidenceMode) -> TestResult {
    let [item] = rows else {
        return Err("one selected physical Item".into());
    };
    let variant = item.variant_of();
    assert_eq!(variant.state(), expected, "linked stats in {mode:?}");
    assert_eq!(
        variant
            .value()
            .and_then(|base| base.target_record_index().value().copied()),
        (expected == SourceValueState::Present).then_some(BASE),
        "physical base in {mode:?}"
    );
    let origin = variant.origin();
    assert_eq!(origin.evidence_mode(), mode, "variant proof mode");
    assert_eq!(
        origin.source_set_complete(),
        mode == EvidenceMode::Checked && expected == SourceValueState::Present,
        "only a checked, decidable variant has complete coverage"
    );
    if mode == EvidenceMode::ValuesOnly {
        assert_eq!(
            origin.contains_encrypted_source(),
            None,
            "unknown encryption"
        );
    }
    Ok(())
}
