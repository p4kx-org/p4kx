// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Check the released flat list against the indexed v3 graph and its linked tables.

use serde_json::Value;

use super::{Result, Routes, nested, source};
use crate::schema_navigation;

pub(super) fn check(routes: &mut Routes<'_>) -> Result {
    let schema = routes.schema;
    let row = routes.configuration("weaponActions")?;
    routes.take("/stats/weapon")?;
    routes.take("/stats/weapon/fireActions")?;
    let old = "/stats/weapon/fireActions/[]";
    source::check_paths(schema, row, &["fireActions/value/[]/value"])?;
    let node = schema_navigation::schema_from(schema, row, "actionNodes/[]")?;
    routes.scalar(&format!("{old}/kind"), node, "sourceType/value", "string")?;
    let sequence = routes.branch(node, "kind", "sequence")?;
    let parallel = routes.branch(node, "kind", "parallel")?;
    source::check_paths(
        schema,
        sequence,
        &["sequenceEntries/value/[]/value/weaponAction/value"],
    )?;
    source::check_paths(schema, parallel, &["weaponActions/value/[]/value"])?;
    let charged = routes.branch(node, "kind", "charged")?;
    source::check_paths(schema, charged, &["weaponAction/value"])?;
    routes.floats(
        old,
        charged,
        &["chargeTime", "overchargeTime", "cooldownTime"],
    )?;
    let beam = routes.branch(node, "kind", "beam")?;
    routes.floats(old, beam, &["fullDamageRange", "zeroDamageRange"])?;
    routes.scalar(&format!("{old}/hitType"), beam, "hitType/value", "string")?;
    let channels = routes.branch(beam, "damagePerSecond/value", "channels")?;
    nested::channels(routes, &format!("{old}/damagePerSecond"), channels)?;
    let tractor = routes.branch(node, "kind", "tractorBeam")?;
    routes.take("/stats/tractorBeam")?;
    routes.floats(
        "/stats/tractorBeam",
        tractor,
        &[
            "fullStrengthDistance",
            "maxAngle",
            "maxDistance",
            "maxForce",
            "maxVolume",
            "minDistance",
            "minForce",
        ],
    )?;
    shots(routes, old, node)?;
    linked(routes)
}

fn shots(routes: &mut Routes<'_>, old: &str, node: &Value) -> Result {
    let schema = routes.schema;
    let single = routes.branch(node, "kind", "single")?;
    let arena = schema_navigation::schema_from(schema, single, "authored")?;
    source::arena(schema, arena, "roots")?;
    routes.take(&format!("{old}/name"))?;
    routes.scalar(
        &format!("{old}/fireRate"),
        single,
        "fireRate/value",
        "integer",
    )?;
    routes.floats(old, single, &["heatPerShot"])?;
    let union = schema_navigation::schema_from(schema, single, "launchParams/value")?;
    for tag in ["rapid", "burst"] {
        let sibling = routes.branch(node, "kind", tag)?;
        source::check_paths(schema, sibling, &["fireRate/value", "heatPerShot/value"])?;
        assert_eq!(
            schema_navigation::schema_from(schema, sibling, "launchParams/value")?,
            union,
            "{tag} shares the tagged declaration schema"
        );
    }
    let branch = source::variant(union, "type", "projectile")?;
    routes.scalar(
        &format!("{old}/pellets"),
        branch,
        "pelletCount/value",
        "integer",
    )?;
    routes.scalar(
        &format!("{old}/ammoCost"),
        branch,
        "ammoCost/value",
        "integer",
    )?;
    let spread = schema_navigation::schema_from(schema, branch, "spreadParams/value")?;
    let path = format!("{old}/spread");
    routes.take(&path)?;
    routes.floats(
        &path,
        spread,
        &["attack", "decay", "firstAttack", "max", "min"],
    )
}

fn linked(routes: &mut Routes<'_>) -> Result {
    let schema = routes.schema;
    let row =
        schema_navigation::schema_at(schema, "/projections/weaponMagazineResolutions/rows/[]")?;
    source::check_paths(
        schema,
        row,
        &["ownerRecordIndex/value", "componentOrdinal/value"],
    )?;
    let outcome = schema_navigation::schema_from(schema, row, "outcome/value")?;
    for tag in ["ownContainer", "linkedContainer"] {
        let branch = source::variant(outcome, "type", tag)?;
        source::check_paths(schema, branch, &["containerOrdinal/value"])?;
        if tag == "linkedContainer" {
            source::check_paths(schema, branch, &["magazineRecordIndex/value"])?;
        }
    }
    let settings = routes.configuration("ammoContainers")?;
    routes.scalar(
        "/stats/weapon/ammoCapacity",
        settings,
        "maxAmmoCount/value",
        "integer",
    )?;
    let bindings = schema_navigation::schema_at(schema, "/declarations/ammoBindings/rows/[]")?;
    let slots = schema_navigation::schema_from(
        schema,
        source::variant(bindings, "type", "containerSlots")?,
        "value",
    )?;
    source::check_paths(
        schema,
        slots,
        &[
            "ownerRecordIndex/value",
            "componentOrdinal/value",
            "primaryAmmo/value/status",
            "primaryAmmo/value/targetRecordIndex/value",
        ],
    )?;
    let row = schema_navigation::schema_at(schema, "/definitions/ammoDefinitions/rows/[]")?;
    source::check_paths(schema, row, &["recordIndex/value"])?;
    let old = "/stats/weapon/ammo";
    routes.take(old)?;
    routes.floats(old, row, &["lifetime", "speed"])?;
    let params = schema_navigation::schema_from(schema, row, "projectileParams/value")?;
    let bullet = routes.branch(params, "kind", "bullet")?;
    let tachyon = routes.branch(params, "kind", "tachyon")?;
    let channels = routes.branch(bullet, "damage/value", "info")?;
    assert_eq!(
        routes.branch(tachyon, "damage/value", "info")?,
        channels,
        "both alternatives preserve the same channel schema"
    );
    nested::channels(routes, &format!("{old}/damage"), channels)?;
    let detonation = schema_navigation::schema_from(schema, params, "detonationParams/value")?;
    nested::explosion(routes, old, detonation, "detonation", "detonationDamage")
}
