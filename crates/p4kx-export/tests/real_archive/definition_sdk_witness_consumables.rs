// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::component_definitions::{
    ConsumableEffect, ConsumableEffectParameters as EffectParameters, ConsumableSubtype,
    ConsumableType,
};
use p4kx_export::catalog_queries::{DefinitionStatus, SourceRecordReference};
use p4kx_extraction::{RecordTree, SourcedValue, StructValue, Value as Original, ValueError};
use serde_json::Value;

use super::{
    TestResult, Trace, absent_or_null, field_value, selected_array, single_with_source,
    text_with_source,
};

pub(crate) fn consumable_type<'source>(
    row: &ConsumableType<'_>,
    full: &Value,
    original: &RecordTree<'source>,
    trace: &Trace<'_, 'source>,
) -> TestResult {
    text_with_source(
        row.type_name(),
        field_value(full, "typeName")?,
        original.field("typeName"),
        trace,
    )?;
    let mut good = false;
    for (raw, cell, full) in selected_array(
        row.subtypes(),
        field_value(full, "subtypes")?,
        original.field("subtypes"),
        trace,
    )? {
        good |= subtype_link(cell, full, raw, trace)?;
    }
    assert!(
        good,
        "ConsumableType must exercise at least one resolved subtype Reference"
    );
    Ok(())
}

fn subtype_link<'source>(
    cell: &SourcedValue<Box<SourceRecordReference<'_>>>,
    full: &Value,
    raw: &Original<'source>,
    trace: &Trace<'_, 'source>,
) -> TestResult<bool> {
    match raw {
        Original::Reference(reference) => {
            let actual = cell
                .value()
                .ok_or("the original subtype Reference is retained")?;
            assert!(
                actual.guid().value() == Some(&reference.guid()),
                "original subtype GUID in its ordered slot"
            );
            assert!(
                actual.resolved_index() == Some(reference.record_index()),
                "physical original subtype target"
            );
            trace.check(full, raw, "selector")?;
            Ok(true)
        }
        Original::Error(ValueError::DanglingReference { guid }) => {
            let actual = cell
                .value()
                .ok_or("the dangling original subtype Reference is retained")?;
            assert!(
                actual.guid().value() == Some(guid),
                "dangling subtype GUID retains its slot"
            );
            assert!(
                matches!(actual.status(), DefinitionStatus::Dangling),
                "explicit dangling Reference"
            );
            trace.part(full, raw, "$error.guid", "selector")?;
            Ok(false)
        }
        _ => {
            absent_or_null(cell, Some(raw))?;
            trace.check(full, raw, "selector")?;
            Ok(false)
        }
    }
}

pub(crate) fn consumable_subtype<'source>(
    row: &ConsumableSubtype<'_>,
    full: &Value,
    original: &RecordTree<'source>,
    trace: &Trace<'_, 'source>,
) -> TestResult {
    text_with_source(
        row.type_name(),
        field_value(full, "typeName")?,
        original.field("typeName"),
        trace,
    )?;
    let mut positive = false;
    for (raw, cell, full) in selected_array(
        row.effects(),
        field_value(full, "effectsPerMicroSCU")?,
        original.field("effectsPerMicroSCU"),
        trace,
    )? {
        match raw {
            Original::Struct(authored) => {
                let full = field_value(full, "value")?;
                let effect = cell.value().ok_or("typed original consumable effect")?;
                positive |= verify_effect(effect, full, authored, trace)?;
            }
            raw => absent_or_null(cell, Some(raw))?,
        }
    }
    assert!(
        positive,
        "ConsumableSubtype must exercise an authored scalar effect"
    );
    Ok(())
}

fn verify_effect<'source>(
    effect: &ConsumableEffect<'_>,
    full: &Value,
    authored: &StructValue<'source>,
    trace: &Trace<'_, 'source>,
) -> TestResult<bool> {
    assert!(
        effect.source().source_type().value() == Some(&authored.type_name()),
        "concrete authored effect at the exact list position"
    );
    let authored_scalar = match (authored.type_name(), effect.parameters()) {
        ("ConsumableEffectHealth", EffectParameters::Health { health_change }) => {
            single_with_source(
                health_change,
                field_value(full, "healthChange")?,
                authored.field("healthChange"),
                trace,
            )?
        }
        ("ConsumableEffectResource", EffectParameters::Resource { amount, .. }) => {
            single_with_source(
                amount,
                field_value(full, "amount")?,
                authored.field("amount"),
                trace,
            )?
        }
        (
            "ConsumableEffectModifyActorStatus",
            EffectParameters::ModifyActorStatus {
                stat_point_change,
                stat_cooldown_change,
                ..
            },
        ) => {
            let point = single_with_source(
                stat_point_change,
                field_value(full, "statPointChange")?,
                authored.field("statPointChange"),
                trace,
            )?;
            single_with_source(
                stat_cooldown_change,
                field_value(full, "statCooldownChange")?,
                authored.field("statCooldownChange"),
                trace,
            )? || point
        }
        (
            "ConsumableEffectHealth"
            | "ConsumableEffectResource"
            | "ConsumableEffectModifyActorStatus",
            _,
        ) => return Err("wrong typed parameter family for the original effect".into()),
        _ => false,
    };
    Ok(authored_scalar)
}
