// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Trace mining controls and the ordered laser, rock and filter effect slots.

use serde_json::Value;

use super::{Result, Routes, source};
use crate::schema_navigation;

pub(super) fn check(routes: &mut Routes<'_>) -> Result {
    let laser = routes.configuration("miningLasers")?;
    let root = "/stats/miningLaser";
    routes.take(root)?;
    for name in ["throttleLerpSpeed", "throttleMinimum"] {
        routes.typed(
            &format!("{root}/{name}"),
            laser,
            &format!("{name}/value"),
            "ResourceFloat32",
        )?;
    }
    routes.scalar(
        "/stats/miningLaser/usesPowerThrottle",
        laser,
        "usesPowerThrottle/value",
        "boolean",
    )?;
    routes.typed(
        "/stats/miningLaser/globalParamsGuid",
        laser,
        "globalParams/value/guid/value",
        "Guid",
    )?;
    source::check_paths(
        routes.schema,
        laser,
        &[
            "globalParams/value/status",
            "globalParams/value/targetRecordIndex/value",
        ],
    )?;
    filter(routes, root, laser)?;
    modifiers(routes, root, laser, "miningLaserModifiers/value")?;
    effects(routes)
}

fn effects(routes: &mut Routes<'_>) -> Result {
    let schema = routes.schema;
    let row = routes.configuration("attachableModifiers")?;
    let root = "/stats/miningModifier";
    routes.take(root)?;
    for (name, kind) in [
        ("activationMethod", "string"),
        ("canInterrupt", "boolean"),
        ("charges", "integer"),
        ("isInterruptible", "boolean"),
    ] {
        routes.scalar(
            &format!("{root}/{name}"),
            row,
            &format!("{name}/value"),
            kind,
        )?;
    }
    let charges = schema_navigation::schema_from(schema, row, "charges/value")?;
    assert_eq!(charges["format"], "int32", "authored signed charge count");
    let slots = schema_navigation::schema_from(schema, row, "modifiers/value/[]/value")?;
    for (field, kind) in [
        ("laser", "miningLaser"),
        ("rock", "mineableRock"),
        ("filter", "miningFilter"),
    ] {
        let branch = source::variant(slots, "type", kind)?;
        let effect = schema_navigation::schema_from(schema, branch, "value")?;
        let old = format!("{root}/{field}");
        routes.take(&old)?;
        routes.typed(
            &format!("{old}/lifetime"),
            effect,
            "modifierLifetime/value/lifetime/value",
            "ResourceFloat32",
        )?;
        if field == "filter" {
            filter(routes, &old, effect)?;
        } else {
            modifiers(routes, &old, effect, "miningLaserModifier/value")?;
        }
    }
    Ok(())
}

fn filter(routes: &mut Routes<'_>, old: &str, node: &Value) -> Result {
    routes.typed(
        &format!("{old}/filterModifier"),
        node,
        "filterParams/value/filterModifier/value/value/value",
        "ResourceFloat32",
    )
}

fn modifiers(routes: &mut Routes<'_>, old: &str, node: &Value, path: &str) -> Result {
    let fields = schema_navigation::schema_from(routes.schema, node, path)?;
    routes.scalar(
        &format!("{old}/isOptimalRateGood"),
        fields,
        "isOptimalRateGood/value",
        "boolean",
    )?;
    let modifiers = format!("{old}/modifiers");
    routes.take(&modifiers)?;
    for (field, target) in [
        (
            "catastrophicChargeWindowRate",
            "catastrophicChargeWindowRateModifier",
        ),
        ("clusterFactor", "clusterFactorModifier"),
        ("instability", "laserInstability"),
        ("optimalChargeWindowRate", "optimalChargeWindowRateModifier"),
        ("optimalChargeWindowSize", "optimalChargeWindowSizeModifier"),
        ("resistance", "resistanceModifier"),
        ("shatterDamage", "shatterdamageModifier"),
    ] {
        routes.typed(
            &format!("{modifiers}/{field}"),
            fields,
            &format!("{target}/value/value/value"),
            "ResourceFloat32",
        )?;
    }
    Ok(())
}
