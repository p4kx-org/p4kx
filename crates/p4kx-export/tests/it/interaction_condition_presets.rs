// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::interactions::{
    InteractionConditionDisplay, InteractionConditionPreset, with_interaction_condition_presets,
    with_interaction_condition_presets_from,
};
use p4kx_export::catalog_queries::{CatalogRecordCoverage, CatalogRecordSelection, SourcePayload};
use p4kx_extraction::{DataForgeEntry, Filter, SourceValueState};
use p4kx_testkit::{TestRecord, TestValue};
use serde_json::{Value, json};

use super::fixture;
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::health_origin_assertions as proof;

const ROWS: &str = "/configurations/interactionConditionPresets/rows";
const PICKUP: &str = "InteractionConditionPickUpMissionItem";

#[test]
fn preset_preserves_activation_slots_displays_and_nested_hiding_operands() -> TestResult {
    let (_folder, archive) = common::open(&fixture::database(), DcbOrigin::Encrypted)?;
    with_interaction_condition_presets(
        &archive,
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            assert_eq!(
                snapshot.coverage(),
                &CatalogRecordCoverage::default(),
                "each selected preset and all its authored fields are readable"
            );
            let [preset] = snapshot.rows() else {
                return Err("two interactions share one physical preset".into());
            };
            assert_eq!(
                preset.source().record_index().value(),
                Some(&1),
                "the physical preset follows its referencing entity"
            );
            check_conditions(preset)?;
            check_hiding(preset)
        },
    )??;
    let entry = DataForgeEntry::read(&archive)?;
    with_interaction_condition_presets_from(
        &archive,
        &entry,
        CatalogRecordSelection::RecordIndex(0),
        None,
        |snapshot| assert!(snapshot.rows().is_empty(), "the entity is not a preset"),
    )?;
    Ok(())
}

fn check_conditions(preset: &InteractionConditionPreset<'_>) -> TestResult {
    let Some([first, empty, third]) = preset.conditions().value().map(Vec::as_slice) else {
        return Err("expected two activation slots separated by a null slot".into());
    };
    assert_eq!(
        empty.state(),
        SourceValueState::Null,
        "the middle activation slot is explicitly null"
    );
    for slot in [first, third] {
        let condition = slot.value().ok_or("missing predicate")?;
        assert_eq!(
            condition.source().source_type().value(),
            Some(&PICKUP),
            "the fieldless subclass retains its concrete type in both slots"
        );
        let display = condition
            .condition_display()
            .value()
            .ok_or("missing inherited display")?;
        check_display(display)?;
    }
    Ok(())
}

fn check_display(display: &InteractionConditionDisplay<'_>) -> TestResult {
    assert_eq!(
        display.exclusive_display().value(),
        Some(&false),
        "the inherited display keeps the authored false flag"
    );
    assert_eq!(
        display
            .exclusive_display()
            .origin()
            .contains_encrypted_source(),
        Some(true),
        "the display flag retains its encrypted source marker"
    );
    assert_eq!(
        display.blocked_hint().state(),
        SourceValueState::Null,
        "the declared hint has an explicit null pointer"
    );
    assert_eq!(
        display.auto_store_option().state(),
        SourceValueState::Absent,
        "the display declares no auto-store field"
    );
    let cursor = display
        .blocked_cursor()
        .value()
        .ok_or("missing blocked cursor")?;
    assert_eq!(
        cursor.source_type().value(),
        Some(&"BlockedCursorParams"),
        "the cursor retains its declared structure"
    );
    let [field] = cursor.additional_fields().roots() else {
        return Err("expected the original blocked cursor value".into());
    };
    assert_eq!(
        field.name().value(),
        Some(&"blockedCursor"),
        "the cursor retains its nested field"
    );
    Ok(())
}

fn check_hiding(preset: &InteractionConditionPreset<'_>) -> TestResult {
    let Some([slot]) = preset.condition_to_hide_params().value().map(Vec::as_slice) else {
        return Err("expected one hiding predicate".into());
    };
    let invert = slot.value().ok_or("missing NOT predicate")?;
    assert_eq!(
        invert.source().source_type().value(),
        Some(&"InteractionConditionNOT"),
        "the hiding slot preserves the inversion"
    );
    assert_eq!(
        invert.condition_display().state(),
        SourceValueState::Null,
        "the inversion has no display of its own"
    );
    let operands = invert.source().additional_fields();
    let [field] = operands.roots() else {
        return Err("expected one original operand".into());
    };
    assert_eq!(
        field.name().value(),
        Some(&"condition"),
        "the operand stays under the authored field name"
    );
    let operand = operands.value(field.value()).ok_or("missing operand")?;
    let Some(SourcePayload::Struct {
        source_type,
        fields,
    }) = operand.value().value()
    else {
        return Err("expected a nested predicate".into());
    };
    assert_eq!(
        source_type.value(),
        Some(&PICKUP),
        "the operand retains the concrete pickup type"
    );
    let [display] = fields.as_slice() else {
        return Err("expected the original nested display".into());
    };
    assert_eq!(
        display.name().value(),
        Some(&"conditionDisplay"),
        "the original subtree includes the operand's inherited display"
    );
    Ok(())
}

#[test]
fn selected_owners_keep_their_shared_preset_once() -> TestResult {
    let unrelated = TestRecord::new(
        0x1057_0404,
        "InteractionConditionPreset",
        "FixtureUnrelatedPreset",
        "libs/foundry/records/fixture/unrelated_preset.xml",
    )
    .value("conditions", TestValue::Array(Vec::new()))
    .value("conditionToHideParams", TestValue::Array(Vec::new()));
    let database = fixture::database().record(unrelated);
    let (_folder, archive) = common::open(&database, DcbOrigin::Encrypted)?;
    with_interaction_condition_presets(&archive, CatalogRecordSelection::All, None, |snapshot| {
        assert_eq!(
            snapshot.rows().len(),
            2,
            "the unfiltered source also declares the unrelated preset"
        );
    })?;
    let filter = Filter::new("entities/scitem/fixture/interactions");
    let mut options = common::options();
    options.filter = Some(&filter);
    let built = p4kx_export::build_catalog(&archive, options.with_full_provenance())?;
    let catalog: Value = serde_json::from_slice(built.json())?;
    let [preset] = proof::rows(&catalog, ROWS)? else {
        return Err("filtered owners should retain one reachable preset".into());
    };
    proof::present(
        &preset["source"],
        "guid",
        &json!(common::guid(fixture::PRESET)),
        Some(true),
    )?;
    proof::closure(&catalog)
}
