// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::{
    Archive, Filter, SourceLocation, SourceUseDescription, SourceUseRole, SourceValueState,
};

use self::fixture::{BASE, ComponentCohort, SELECTED, UNREADABLE_AMMO};
use super::TestResult;
use crate::build::original_input::ship_pool_test_input;
use crate::catalog_queries::equipment::ItemSnapshot;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use crate::item::Item;
use crate::item_variant_survey::Selection;
use crate::record_header_field::RecordHeaderField;
use crate::{
    CatalogError, CatalogOptions, CatalogPublicationMode, ExportDiagnosticCode,
    ExportDiagnosticStage, Kind, build_catalog,
};

#[path = "variant_cohort_fixture.rs"]
mod fixture;

#[path = "variant_values_tests.rs"]
mod values;

#[test]
fn unequal_variant_components_do_not_read_the_competing_ammunition() -> TestResult {
    with_selected(ComponentCohort::Different, |snapshot| {
        let [selected] = snapshot.rows() else {
            return Err("exact physical selected Item".into());
        };
        let choice = selected.variant_of();
        let base = choice.value().ok_or("known matching Item base")?;
        assert_eq!(
            base.target_record_index().value().copied(),
            Some(BASE),
            "the readable equal Item still supplies the physical variant base"
        );
        assert!(
            choice.origin().source_set_complete(),
            "a competing Item with different components cannot affect the group"
        );
        assert!(
            snapshot.coverage().incomplete_fields.is_empty(),
            "the selected physical Item is fully covered"
        );
        Ok(())
    })
}

#[test]
fn matching_variant_components_keep_an_unreadable_ammunition_operand() -> TestResult {
    with_selected(ComponentCohort::Matching, |snapshot| {
        let [selected] = snapshot.rows() else {
            return Err("exact physical selected Item".into());
        };
        let choice = selected.variant_of();
        assert_eq!(
            choice.state(),
            SourceValueState::Unreadable,
            "an equal component key can change the winner when its selected ammo is unreadable"
        );
        assert!(
            choice.value().is_none() && !choice.origin().source_set_complete(),
            "a readable candidate cannot substitute for the unreadable competing operand"
        );
        assert_eq!(
            snapshot.coverage().incomplete_fields.as_slice(),
            [SELECTED],
            "the covered owner retains the incomplete decision"
        );
        assert_eq!(
            selected.variant_failed_source_uses().len(),
            0,
            "the marker profile keeps the unreadable value without attempted-use identifiers"
        );
        Ok(())
    })
}

#[test]
fn normal_variant_failure_retains_the_exact_attempt_and_diagnostic_row() -> TestResult {
    let (_folder, archive) = fixture::open_cohort(ComponentCohort::Matching)?;
    let filter = Filter::new("*/fixture/C_Selected");
    let mut options = CatalogOptions {
        filter: Some(&filter),
        ..CatalogOptions::new(std::time::UNIX_EPOCH)
    };
    let Err(CatalogError::IncompleteExport(refusal)) =
        build_catalog(&archive, options.with_full_provenance())
    else {
        return Err("Normal must refuse an undecidable selected Item variant".into());
    };
    let health = refusal.health();
    let item_health = health.kind(Kind::Items).ok_or("Item publication health")?;
    assert_eq!(
        item_health.failed_derived_projections, 1,
        "the selected Item is counted once independently of ordinary source reads"
    );
    let witness = health
        .diagnostics()
        .iter()
        .filter(|diagnostic| {
            diagnostic.kind == Some(Kind::Items)
                && diagnostic.stage == ExportDiagnosticStage::DerivedProjection
                && diagnostic.code == ExportDiagnosticCode::DerivedProjectionFailure
        })
        .flat_map(crate::ExportDiagnostic::examples)
        .find(|example| example.field_text().value() == Some("variantOf"))
        .ok_or("the accounted Item variant decision")?;
    assert_eq!(
        witness.record_index().value().copied(),
        Some(SELECTED),
        "the retained row is the failure subject"
    );
    let origin = witness.field().origin();
    assert!(
        !origin.source_set_complete(),
        "a failed derivation cannot certify its evidence"
    );
    assert!(
        refusal.source_inventory().iter_uses().any(|used| {
            attempted_ammo_body(used)
                && witness.failed_source_uses().contains(used.id())
                && !origin.source_uses_refs().contains(used.id())
        }),
        "the refusal retains the same original attempted physical ammunition read"
    );

    let receipt = serde_json::to_value(witness)?;
    assert!(
        receipt["failedSourceUses"]
            .as_array()
            .is_some_and(|attempts| !attempts.is_empty()),
        "the report serializes the original attempts independently of the field origin"
    );

    options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    check_partial_publication(&archive, &options)
}

#[test]
fn selected_variant_keeps_the_full_group_identity_and_wire_evidence() -> TestResult {
    let (_folder, archive) = fixture::open_selected_group()?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let all = parsed.with_item_variant_witness(
        CatalogRecordSelection::All,
        |snapshot| -> Result<_, Box<dyn Error>> {
            let find = |index| {
                snapshot.rows().iter().find(|row| {
                    row.source().source().record_index().value().copied() == Some(index)
                })
            };
            let first = find(0).ok_or("first physical peer")?;
            let selected = find(1).ok_or("selected peer")?;
            let winner = find(2).ok_or("winning peer")?;
            let singleton = find(3).ok_or("singleton")?;
            assert!(
                std::ptr::eq(first.variant_of(), selected.variant_of()),
                "peers with the same target share one expanded decision allocation"
            );
            assert_eq!(
                selected
                    .variant_of()
                    .value()
                    .and_then(|target| target.target_record_index().value().copied()),
                Some(2),
                "the winning peer differs from the first and selected Records"
            );
            assert_eq!(
                winner.variant_source_use_set_ref(),
                Some(0),
                "the winner shares the first physical peer's proof"
            );
            assert_eq!(
                singleton.variant_source_use_set_ref(),
                None,
                "a single physical member keeps local evidence"
            );
            selected_group_wire(&snapshot, selected)
        },
    )??;
    let selection = CatalogRecordSelection::RecordIndex(1);
    parsed.with_item_variant_witness(selection, |snapshot| -> TestResult {
        let [selected] = snapshot.rows() else {
            return Err("one selected peer".into());
        };
        assert_eq!(
            selected_group_wire(&snapshot, selected)?,
            all,
            "the decision and sorted shared references are byte-identical"
        );
        Ok(())
    })?
}

fn selected_group_wire(
    snapshot: &ItemSnapshot<'_>,
    selected: &Item<'_>,
) -> Result<Vec<u8>, Box<dyn Error>> {
    assert_eq!(
        selected.variant_source_use_set_ref(),
        Some(0),
        "unselected peers still determine the group identity"
    );
    let set = snapshot
        .variant_source_use_sets()
        .get(0)
        .ok_or("group set")?;
    Ok(serde_json::to_vec(&(&selected.variant_of, set))?)
}

#[test]
fn variant_batch_packing_preserves_registered_occurrences_and_wire_inventory() -> TestResult {
    let bytes = fixture::batch_records();
    ship_pool_test_input::with_input(&bytes, Vec::new(), |_, _, forge, input| {
        let origins = input.origins();
        let owner = forge.record(SELECTED).ok_or("the selected Item Record")?;
        let context = input.record_context(&owner)?;
        let source = context.observe_header(RecordHeaderField::Guid, SourceUseRole::Selector)?;
        let original_id = source.reference().clone();
        drop(source);

        let mut selection = Selection::default();
        selection.include(SELECTED, Some(fixture::item_key(forge, SELECTED)?));
        let variants = selection.prepare(input, None)?;
        assert!(
            !variants.sets()?.is_empty(),
            "the selected Item has cohort evidence"
        );
        assert!(
            origins.uses.packed_use_count()? > 0,
            "the physical Item survey crosses a completed batch"
        );

        let before = serde_json::to_vec(&origins.uses.freeze()?)?;
        let reopened = context.observe_header(RecordHeaderField::Guid, SourceUseRole::Selector)?;
        assert!(
            std::ptr::eq(original_id.as_str(), reopened.reference().as_str()),
            "reopening the registered occurrence preserves its exact identity"
        );
        drop(reopened);
        assert_eq!(
            serde_json::to_vec(&origins.uses.finish_with(|| Ok::<(), CatalogError>(()))?)?,
            before,
            "packing and reopening preserve the exact Full inventory"
        );
        Ok(())
    })
}

fn check_partial_publication(archive: &Archive, options: &CatalogOptions<'_>) -> TestResult {
    let partial = build_catalog(archive, options.with_full_provenance())?;
    let catalog: serde_json::Value = serde_json::from_slice(partial.json())?;
    assert_eq!(
        catalog
            .pointer("/items/0/variantOf/state")
            .and_then(serde_json::Value::as_str),
        Some("unreadable"),
        "diagnostic publication keeps the physical Item and its unavailable variant"
    );
    Ok(())
}

fn attempted_ammo_body(used: &SourceUseDescription) -> bool {
    used.role() == SourceUseRole::Attempted
        && matches!(used.location(), SourceLocation::DataForge { record_index, field }
            if *record_index == UNREADABLE_AMMO && field.is_empty())
}

fn with_selected(
    cohort: ComponentCohort,
    inspect: impl FnOnce(ItemSnapshot<'_>) -> TestResult,
) -> TestResult {
    let (_folder, archive) = fixture::open_cohort(cohort)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let selection = CatalogRecordSelection::RecordIndex(SELECTED);
    parsed.with_items(selection, None, |snapshot| {
        assert_eq!(
            snapshot.source_inventory().source_count(),
            0,
            "marker sources"
        );
        assert_eq!(snapshot.source_inventory().use_count(), 0, "marker uses");
        inspect(snapshot)
    })??;
    parsed.with_item_variant_witness(selection, |snapshot| {
        verify_attempted_operand(&snapshot, cohort)
    })?
}

fn verify_attempted_operand(snapshot: &ItemSnapshot<'_>, cohort: ComponentCohort) -> TestResult {
    let [item] = snapshot.rows() else {
        return Err("the exact Full Item witness".into());
    };
    let mut attempts = snapshot
        .source_inventory()
        .iter_uses()
        .filter(|used| attempted_ammo_body(used));
    match cohort {
        ComponentCohort::Different => assert!(
            attempts.next().is_none(),
            "the pruned peer's unreadable ammunition cannot enter source evidence"
        ),
        ComponentCohort::Matching => assert!(
            attempts.any(
                |attempt| item.variant_failed_source_uses().contains(attempt.id())
                    && !item
                        .variant_of()
                        .origin()
                        .source_uses_refs()
                        .contains(attempt.id())
            ),
            "the exact unsuccessful read cannot count as a contributing input"
        ),
    }
    Ok(())
}
