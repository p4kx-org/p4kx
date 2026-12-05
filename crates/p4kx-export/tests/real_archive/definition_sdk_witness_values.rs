// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::ResourceFloat32;
use p4kx_export::catalog_queries::equipment::component_definitions::{
    DamageResistanceMacro, DurabilityResistanceEntry, MiningLaserGlobalDefinition,
    TurretHealthModifier,
};
use p4kx_extraction::{RecordTree, SourceValueState, SourcedValue, StructValue, Value as Original};
use serde_json::Value;

use super::{TestResult, Trace};
use crate::real_archive_item_components::cell as field_value;

#[path = "definition_sdk_witness_consumables.rs"]
mod consumables;
pub(super) use consumables::{consumable_subtype, consumable_type};

pub(super) fn mining_with_source<'source>(
    row: &MiningLaserGlobalDefinition<'_>,
    full: &Value,
    original: &RecordTree<'source>,
    trace: &Trace<'_, 'source>,
) -> TestResult {
    let mut positive = false;
    for (field, cell) in [
        ("throttleChangePerAction", row.throttle_change_per_action()),
        ("throttleAccPeriod", row.throttle_acc_period()),
        ("throttleAccFactor", row.throttle_acc_factor()),
        ("throttleHoldAccFactor", row.throttle_hold_acc_factor()),
    ] {
        positive |= single_with_source(
            cell,
            field_value(full, field)?,
            original.field(field),
            trace,
        )?;
    }
    for (field, cell) in [
        (
            "blockThrottleChangeWhenNotFiring",
            row.block_throttle_change_when_not_firing(),
        ),
        ("throttleResetOnStopFire", row.throttle_reset_on_stop_fire()),
    ] {
        match original.field(field) {
            Some(raw @ Original::Bool(value)) => {
                assert!(
                    cell.value() == Some(value),
                    "exact authored throttle toggle"
                );
                trace.check(field_value(full, field)?, raw, "payload")?;
            }
            raw => absent_or_null(cell, raw)?,
        }
    }
    mining_audio(row, full, original, trace)?;
    assert!(
        positive,
        "MiningLaserGlobalParams must exercise authored throttle payload"
    );
    Ok(())
}

fn mining_audio<'source>(
    row: &MiningLaserGlobalDefinition<'_>,
    full: &Value,
    original: &RecordTree<'source>,
    trace: &Trace<'_, 'source>,
) -> TestResult {
    for (field, wire, cell) in [
        ("throttleRTPC", "throttleRtpc", row.throttle_rtpc()),
        (
            "mineableGlowStrengthRTPC",
            "mineableGlowStrengthRtpc",
            row.mineable_glow_strength_rtpc(),
        ),
        (
            "mineableOptimalBreakZoneRTPC",
            "mineableOptimalBreakZoneRtpc",
            row.mineable_optimal_break_zone_rtpc(),
        ),
    ] {
        match original.field(field) {
            Some(Original::Struct(raw)) => {
                let control = cell.value().ok_or("a retained authored RTPC control")?;
                match raw.field("rtpc") {
                    Some(raw @ Original::String(value)) => {
                        let name = control.rtpc();
                        assert!(
                            name.value().map(String::as_str) == Some(*value),
                            "exact original RTPC string"
                        );
                        let output = field_value(field_value(full, wire)?, "value")?;
                        trace.check(field_value(output, "rtpc")?, raw, "payload")?;
                    }
                    raw => absent_or_null(control.rtpc(), raw)?,
                }
            }
            raw => absent_or_null(cell, raw)?,
        }
    }
    Ok(())
}

pub(super) fn armor<'source>(
    row: &DamageResistanceMacro<'_>,
    full: &Value,
    original: &RecordTree<'source>,
    trace: &Trace<'_, 'source>,
) -> TestResult {
    let Some(Original::Struct(raw)) = original.field("damageResistance") else {
        return Err("select a DamageResistanceMacro with an original authored body".into());
    };
    let body = row
        .damage_resistance()
        .value()
        .ok_or("typed resistance body")?;
    let full = member_value(full, "damageResistance")?;
    let mut positive = false;
    for (field, key, cell) in [
        ("PhysicalResistance", "physical", body.channels().physical()),
        ("EnergyResistance", "energy", body.channels().energy()),
        (
            "DistortionResistance",
            "distortion",
            body.channels().distortion(),
        ),
        ("ThermalResistance", "thermal", body.channels().thermal()),
        (
            "BiochemicalResistance",
            "biochemical",
            body.channels().biochemical(),
        ),
        ("StunResistance", "stun", body.channels().stun()),
    ] {
        let original = raw.field(field);
        match original {
            Some(Original::Struct(authored)) => {
                let typed = cell.value().ok_or("retained typed resistance channel")?;
                positive |=
                    verify_resistance_channel(typed, member_value(full, key)?, authored, trace)?;
            }
            raw => absent_or_null(cell, raw)?,
        }
    }
    assert!(
        positive,
        "the resistance macro exercises original multiplier bits"
    );
    Ok(())
}

fn verify_resistance_channel<'source>(
    typed: &DurabilityResistanceEntry,
    full: &Value,
    authored: &StructValue<'source>,
    trace: &Trace<'_, 'source>,
) -> TestResult<bool> {
    let multiplier = single_with_source(
        typed.multiplier(),
        field_value(full, "multiplier")?,
        authored.field("Multiplier"),
        trace,
    )?;
    for (field, key, cell) in [
        ("Threshold", "threshold", typed.threshold()),
        ("DamageCap", "damageCap", typed.damage_cap()),
        ("DamageCapLimit", "damageCapLimit", typed.damage_cap_limit()),
    ] {
        single_with_source(cell, field_value(full, key)?, authored.field(field), trace)?;
    }
    Ok(multiplier)
}

pub(super) fn turret<'source>(
    row: &TurretHealthModifier<'_>,
    full: &Value,
    original: &RecordTree<'source>,
    trace: &Trace<'_, 'source>,
) -> TestResult {
    let Some(Original::Struct(raw)) = original.field("damageMovementModifier") else {
        return Err("select a turret modifier with an original damage movement curve".into());
    };
    let curve = row
        .damage_movement_modifier()
        .value()
        .ok_or("typed original curve")?;
    let curve_wire = member_value(full, "damageMovementModifier")?;
    let mut positive = false;
    for (raw, cell, full) in selected_array(
        curve.points(),
        field_value(curve_wire, "points")?,
        raw.field("points"),
        trace,
    )? {
        match raw {
            Original::Struct(authored) => {
                let point = cell.value().ok_or("typed original curve knot")?;
                let full = field_value(full, "value")?;
                positive |= single_with_source(
                    point.x(),
                    field_value(full, "x")?,
                    authored.field("x"),
                    trace,
                )?;
                single_with_source(
                    point.y(),
                    field_value(full, "y")?,
                    authored.field("y"),
                    trace,
                )?;
            }
            raw => absent_or_null(cell, Some(raw))?,
        }
    }
    assert!(
        positive,
        "the modifier curve exercises an authored knot payload"
    );
    Ok(())
}

type ArraySlot<'row, 'source, Row> = (
    &'row Original<'source>,
    &'row SourcedValue<Row>,
    &'row Value,
);

fn selected_array<'row, 'source, Row>(
    cell: &'row SourcedValue<Vec<SourcedValue<Row>>>,
    full: &'row Value,
    original: Option<&'row Original<'source>>,
    trace: &Trace<'_, 'source>,
) -> TestResult<impl Iterator<Item = ArraySlot<'row, 'source, Row>>> {
    let Some(value @ Original::Array(raw)) = original else {
        return Err("select a witness with an original array".into());
    };
    let actual = cell.value().ok_or("retained typed array")?;
    let full_slots = field_value(full, "value")?
        .as_array()
        .ok_or("the retained Full slots must be an array")?;
    assert!(!raw.is_empty(), "the source witness has a populated array");
    assert!(
        raw.len() == actual.len() && actual.len() == full_slots.len(),
        "one typed slot per original array occurrence"
    );
    trace.check(full, value, "selector")?;
    Ok(raw
        .iter()
        .zip(actual)
        .zip(full_slots)
        .map(|((raw, typed), wire)| (raw, typed, wire)))
}

fn member_value<'row>(row: &'row Value, key: &str) -> TestResult<&'row Value> {
    field_value(field_value(row, key)?, "value")
}

fn single_with_source<'source>(
    cell: &SourcedValue<ResourceFloat32>,
    full: &Value,
    raw: Option<&Original<'source>>,
    trace: &Trace<'_, 'source>,
) -> TestResult<bool> {
    match raw {
        Some(raw @ Original::Single(number)) => {
            assert!(
                cell.value().map(ResourceFloat32::raw_bits) == Some(number.to_bits()),
                "exact authored Single bits"
            );
            trace.check(full, raw, "payload")?;
            Ok(true)
        }
        raw => {
            absent_or_null(cell, raw)?;
            Ok(false)
        }
    }
}

pub(super) fn text_with_source<'source>(
    cell: &SourcedValue<&str>,
    full: &Value,
    raw: Option<&Original<'source>>,
    trace: &Trace<'_, 'source>,
) -> TestResult {
    match raw {
        Some(raw @ Original::String(label)) => {
            assert!(cell.value() == Some(label), "exact authored string");
            trace.check(full, raw, "payload")
        }
        raw => absent_or_null(cell, raw),
    }
}

fn absent_or_null<T>(cell: &SourcedValue<T>, original: Option<&Original<'_>>) -> TestResult {
    let state = match original {
        None => SourceValueState::Absent,
        Some(Original::Null) => SourceValueState::Null,
        _ => return Err("unexpected original value kind in the selected witness".into()),
    };
    assert!(
        cell.state() == state && cell.value().is_none(),
        "exact absent or null source state"
    );
    Ok(())
}
