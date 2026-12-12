// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Check the wire paths of statistics split across tagged configuration rows.

use serde_json::Value;

use super::{Result, Routes};
use crate::schema_navigation;

pub(super) fn check(routes: &mut Routes<'_>) -> Result {
    let row = routes.configuration("itemRadars")?;
    routes.take("/stats/radar")?;
    for (name, target) in [
        (
            "aimAssistDistanceMax",
            "aimAssist/value/distanceMaxAssignment",
        ),
        (
            "aimAssistDistanceMin",
            "aimAssist/value/distanceMinAssignment",
        ),
        (
            "aimAssistOutsideRangeBuffer",
            "aimAssist/value/outsideRangeBufferDistance",
        ),
        ("pingCooldownTime", "pingProperties/value/cooldownTime"),
    ] {
        routes.typed(
            &format!("/stats/radar/{name}"),
            row,
            &format!("{target}/value"),
            "ResourceFloat32",
        )?;
    }
    let config = routes.configuration("missileConfigurations")?;
    let old = "/stats/missile";
    routes.take(old)?;
    routes.typed(
        &format!("{old}/linearSpeed"),
        config,
        "guidance/value/linearSpeed/value",
        "ResourceFloat32",
    )?;
    let fields = schema_navigation::schema_from(routes.schema, config, "targeting/value")?;
    routes.floats(
        old,
        fields,
        &["lockTime", "lockingAngle", "lockRangeMin", "lockRangeMax"],
    )?;
    routes.scalar(
        &format!("{old}/trackingSignalType"),
        fields,
        "trackingSignalType/value",
        "string",
    )?;
    let row = routes.configuration("explosives")?;
    let payload = routes.branch(row, "configuration/value", "missile")?;
    explosion(routes, old, payload, "explosion", "damage")?;
    modifiers(routes)
}

fn modifiers(routes: &mut Routes<'_>) -> Result {
    let row = routes.configuration("attachableModifiers")?;
    let entry = routes.branch(row, "modifiers/value/[]/value", "weapon")?;
    let root = "/stats/miningModifier/fireActionModifiers";
    routes.take(root)?;
    let old = format!("{root}/[]");
    routes.scalar(
        &format!("{old}/fireActionIndex"),
        entry,
        "fireActionIndex/value",
        "integer",
    )?;
    routes.typed(
        &format!("{old}/lifetime"),
        entry,
        "modifierLifetime/value/lifetime/value",
        "ResourceFloat32",
    )?;
    let stats = schema_navigation::schema_from(
        routes.schema,
        entry,
        "weaponModifier/value/weaponStats/value",
    )?;
    routes.floats(&old, stats, &["damageMultiplier"])?;
    let root = "/stats/weaponModifier";
    routes.take(root)?;
    for (name, fields) in [
        (
            "salvage",
            &[
                "extractionEfficiency",
                "radiusMultiplier",
                "salvageSpeedMultiplier",
            ][..],
        ),
        (
            "tractor",
            &[
                "forceMultiplier",
                "fullStrengthDistMultiplier",
                "maxDistMultiplier",
                "maxVolumeMultiplier",
            ][..],
        ),
    ] {
        let old = format!("{root}/{name}");
        routes.take(&old)?;
        let node =
            schema_navigation::schema_from(routes.schema, stats, &format!("{name}Modifier/value"))?;
        routes.floats(&old, node, fields)?;
    }
    Ok(())
}

pub(super) fn explosion(
    routes: &mut Routes<'_>,
    old: &str,
    node: &Value,
    prefix: &str,
    damage: &str,
) -> Result {
    let body = schema_navigation::schema_from(routes.schema, node, "explosionParams/value")?;
    for (suffix, target) in [("MinRadius", "minRadius"), ("MaxRadius", "maxRadius")] {
        routes.typed(
            &format!("{old}/{prefix}{suffix}"),
            body,
            &format!("{target}/value"),
            "ResourceFloat32",
        )?;
    }
    let info = routes.branch(body, "damage/value", "info")?;
    channels(routes, &format!("{old}/{damage}"), info)
}

pub(super) fn channels(routes: &mut Routes<'_>, old: &str, node: &Value) -> Result {
    routes.take(old)?;
    routes.floats(
        old,
        node,
        &[
            "biochemical",
            "distortion",
            "energy",
            "physical",
            "stun",
            "thermal",
        ],
    )
}
