// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Trace suit resistance references and shield generator values to their physical rows.

use super::{Result, Routes, source};
use crate::schema_navigation;

pub(super) fn check(routes: &mut Routes<'_>) -> Result {
    let generator = routes.configuration("shieldGenerators")?;
    routes.take("/stats/shield")?;
    for field in [
        "damagedRegenDelay",
        "decayRatio",
        "downedRegenDelay",
        "maxHealth",
        "maxRegen",
    ] {
        routes.typed(
            &format!("/stats/shield/{field}"),
            generator,
            &format!("{field}/value"),
            "ResourceNumber",
        )?;
    }
    suit(routes)
}

fn suit(routes: &mut Routes<'_>) -> Result {
    let suit = routes.configuration("suitArmor")?;
    routes.take("/stats/armor")?;
    routes.typed(
        "/stats/armor/integrityMilestoneToBreak",
        suit,
        "integrityMilestoneToBreak/value",
        "ResourceFloat32",
    )?;
    let schema = routes.schema;
    let reference = schema_navigation::schema_from(schema, suit, "damageResistance/value")?;
    source::check_paths(schema, reference, &["status", "guid/value"])?;
    super::super::check_shape(
        schema,
        "/configurations/suitArmor/rows/[]/damageResistance/value/targetRecordIndex/value",
        schema,
        "/definitions/damageResistanceMacros/rows/[]/source/recordIndex/value",
    )?;
    let body = schema_navigation::schema_at(
        schema,
        "/definitions/damageResistanceMacros/rows/[]/damageResistance/value",
    )?;
    let root = "/stats/armor/damageResistance";
    routes.take(root)?;
    routes.scalar(
        &format!("{root}/ignoreMeleeDamage"),
        body,
        "ignoreMeleeDamage/value",
        "boolean",
    )?;
    for channel in [
        "biochemical",
        "distortion",
        "energy",
        "physical",
        "stun",
        "thermal",
    ] {
        let old = format!("{root}/{channel}");
        routes.take(&old)?;
        let entry = schema_navigation::schema_from(schema, body, &format!("{channel}/value"))?;
        for field in ["damageCap", "damageCapLimit", "multiplier", "threshold"] {
            routes.typed(
                &format!("{old}/{field}"),
                entry,
                &format!("{field}/value"),
                "ResourceFloat32",
            )?;
        }
    }
    Ok(())
}
