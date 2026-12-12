// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Guid, RecordTree, Value as Original, ValueError};
use serde_json::Value;

use super::{
    TestResult, carrier_value, check_ordered, check_scalar, non_present_state, value_at_state,
};

#[derive(Default)]
pub(super) struct Counts {
    pub(super) allies: usize,
    pub(super) enemies: usize,
    pub(super) overrides: usize,
    pub(super) reputations: usize,
    pub(super) dangling_reputations: usize,
}

pub(super) enum Target {
    Resolved(u32),
    Dangling,
    Other,
}

pub(super) fn verify(row: &Value, tree: &RecordTree<'_>, counts: &mut Counts) -> TestResult {
    counts.allies += check_ordered(
        row,
        "alliedFactions",
        tree.field("alliedFactions"),
        check_ally_or_enemy,
    )?;
    counts.enemies += check_ordered(
        row,
        "enemyFactions",
        tree.field("enemyFactions"),
        check_ally_or_enemy,
    )?;
    counts.overrides += check_ordered(
        row,
        "friendlyFireBehaviorOverrides",
        tree.field("friendlyFireBehaviorOverrides"),
        check_override,
    )?;
    let reputation = row
        .get("factionReputationRef")
        .ok_or("Faction reputation carrier")?;
    match check_reference(reputation, tree.field("factionReputationRef"))? {
        Target::Resolved(_) => counts.reputations += 1,
        Target::Dangling => counts.dangling_reputations += 1,
        Target::Other => {}
    }
    Ok(())
}

fn check_ally_or_enemy(slot: &Value, original: &Original<'_>) -> TestResult {
    check_reference(slot, Some(original))?;
    Ok(())
}

fn check_override(slot: &Value, original: &Original<'_>) -> TestResult {
    let Original::Struct(fields) = original else {
        carrier_value(slot, non_present_state(Some(original)))?;
        return Ok(());
    };
    let rule = carrier_value(slot, "present")?;
    if value_at_state(rule, "sourceType", "present")?.as_str() != Some(fields.type_name()) {
        return Err("friendly-fire override type differs from its source".into());
    }
    for field in ["reactionType", "shouldAllowFriendlyFire"] {
        check_scalar(rule, field, fields.field(field))?;
    }
    Ok(())
}

pub(super) fn check_reference(slot: &Value, original: Option<&Original<'_>>) -> TestResult<Target> {
    match original {
        Some(Original::Reference(target)) if target.location().is_none() => {
            let link = checked_link(slot, target.guid(), "present")?;
            if value_at_state(link, "targetRecordIndex", "present")?.as_u64()
                != Some(u64::from(target.record_index()))
                || value_at_state(link, "recordPath", "present")?.as_str()
                    != Some(target.record_path())
                || value_at_state(link, "targetType", "present")?.as_str()
                    != Some(target.type_name())
            {
                return Err("physical reference target differs from its original slot".into());
            }
            Ok(Target::Resolved(target.record_index()))
        }
        Some(Original::Error(ValueError::DanglingReference { guid })) => {
            check_unresolved(slot, *guid, "dangling")?;
            Ok(Target::Dangling)
        }
        Some(Original::Error(ValueError::UnexpectedReferenceType { guid, .. })) => {
            check_unresolved(slot, *guid, "unexpectedTargetType")?;
            Ok(Target::Other)
        }
        other => {
            carrier_value(slot, non_present_state(other))?;
            Ok(Target::Other)
        }
    }
}

fn checked_link<'row>(slot: &'row Value, guid: Guid, status: &str) -> TestResult<&'row Value> {
    let link = carrier_value(slot, "present")?;
    if value_at_state(link, "guid", "present")?.as_str() != Some(guid.to_string().as_str())
        || link.get("status").and_then(Value::as_str) != Some(status)
    {
        return Err("reference identity differs from its original slot".into());
    }
    Ok(link)
}

fn check_unresolved(slot: &Value, guid: Guid, status: &str) -> TestResult {
    let link = checked_link(slot, guid, status)?;
    for field in ["targetRecordIndex", "recordPath", "targetType"] {
        value_at_state(link, field, "absent")?;
    }
    Ok(())
}
