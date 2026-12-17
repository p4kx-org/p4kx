// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_extraction::{Archive, Filter, OpenOptions};
use p4kx_testkit::{ArchiveBuilder, TestEntry};
use serde_json::{Value, json};

use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use crate::{CatalogOptions, build_catalog, marker_projection};

#[path = "actor_environment_fixture.rs"]
mod fixture;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[test]
fn actor_settings_preserve_owner_values_and_sdk_marker_parity() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", fixture::data()).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with(
        &path,
        OpenOptions::new().key(Some(p4kx_testkit::test_key())),
    )?;
    let catalog = build_catalog(
        &archive,
        CatalogOptions::new(UNIX_EPOCH).with_full_provenance(),
    )?;
    let mut json: Value = serde_json::from_slice(catalog.json())?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let reactions = session.with_actor_force_reactions(
        CatalogRecordSelection::RecordIndex(0),
        None,
        |snapshot| json_rows(snapshot.rows()),
    )??;
    let movement = session.with_actor_movement_modifiers(
        CatalogRecordSelection::RecordIndex(1),
        None,
        |snapshot| json_rows(snapshot.rows()),
    )??;
    let status = session.with_actor_status_effects(
        CatalogRecordSelection::RecordIndex(2),
        None,
        |snapshot| json_rows(snapshot.rows()),
    )??;
    for (name, projected) in [
        ("actorForceReactions", &reactions),
        ("actorMovementModifiers", &movement),
        ("actorStatusEffects", &status),
    ] {
        let rows = json
            .pointer_mut(&format!("/configurations/{name}/rows"))
            .ok_or("missing actor configuration table")?;
        assert_eq!(rows.as_array().map(Vec::len), Some(1), "{name}");
        marker_projection::project_full_value(rows)?;
        assert_eq!(rows, projected, "SDK and catalog disagree on {name}");
    }
    check_wind(&reactions, &movement)?;
    check_status(&status)
}

#[test]
fn actor_filter_limits_records_without_losing_declared_tables() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    ArchiveBuilder::v2()
        .entry(TestEntry::stored("Data/Game2.dcb", fixture::data()))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let filter = Filter::new("actor/status");
    let mut options = CatalogOptions::new(UNIX_EPOCH);
    options.filter = Some(&filter);
    let catalog = build_catalog(&archive, options.with_full_provenance())?;
    let value: Value = serde_json::from_slice(catalog.json())?;
    for (table, count) in [
        ("actorForceReactions", 0),
        ("actorMovementModifiers", 0),
        ("actorStatusEffects", 1),
    ] {
        let owner = value
            .pointer(&format!("/configurations/{table}"))
            .ok_or("table")?;
        assert_eq!(
            owner.get("availability"),
            Some(&json!("available")),
            "{table}"
        );
        assert_eq!(
            owner.get("rows").and_then(Value::as_array).map(Vec::len),
            Some(count),
            "{table}"
        );
    }
    Ok(())
}

fn json_rows(rows: &[impl serde::Serialize]) -> serde_json::Result<Value> {
    serde_json::from_slice(&serde_json::to_vec(rows)?)
}

fn check_wind(reactions: &Value, movement: &Value) -> TestResult {
    let sustained = reactions
        .pointer("/0/sustainedForceConfig/value")
        .ok_or("sustained")?;
    let range = sustained
        .pointer("/windToLeanForceRange/value")
        .ok_or("range")?;
    scalar(range, "minimum", 10.0);
    scalar(range, "maximum", 24.0);
    let impulse = sustained
        .pointer("/windImpulseConfig/value")
        .ok_or("impulse")?;
    assert_eq!(impulse.pointer("/enabled/value"), Some(&json!(false)));
    scalar(impulse, "forceSmoothingDuration", 0.4);
    scalar(impulse, "minForceToTriggerImpulse", 40.0);
    let external = movement
        .pointer("/0/externalForceModifiers/value")
        .ok_or("external force modifiers")?;
    assert_eq!(
        external.pointer("/additionalFields/roots/0/name/value"),
        Some(&json!("gForce"))
    );
    let wind = external.pointer("/wind/value").ok_or("wind")?;
    for (name, number) in [
        ("forceSmoothDuration", 1.0),
        ("minAngleForSlowdown", 35.0),
        ("maxAngleForSlowdown", 110.0),
        ("minMagnitudeForSlowdown", 18.0),
        ("maxMagnitudeForSlowdown", 32.0),
        ("forceSlowdownSpeedMultiplier", 0.65),
        ("minMagnitudeToDisableSprint", 27.0),
    ] {
        scalar(wind, name, number);
    }
    assert_eq!(
        wind.pointer("/maxAngleToDisableSprint/state"),
        Some(&json!("absent"))
    );
    Ok(())
}

fn check_status(rows: &Value) -> TestResult {
    let stats = rows
        .pointer("/0/actorStats/value")
        .ok_or("actor statistics")?;
    assert_eq!(
        stats.pointer("/0/value/effectSetup/state"),
        Some(&json!("null"))
    );
    assert_eq!(
        stats.pointer("/1/value/effectSetup/value/actorStatuses/state"),
        Some(&json!("absent")),
        "a preset has no inline statuses"
    );
    assert_eq!(
        stats.pointer("/1/value/effectSetup/value/additionalFields/roots/0/name/value"),
        Some(&json!("other"))
    );
    assert_eq!(
        stats.pointer("/2/value/statType/value"),
        Some(&json!("FixtureStat"))
    );
    let statuses = stats
        .pointer("/2/value/effectSetup/value/actorStatuses/value")
        .ok_or("statuses")?;
    assert_eq!(statuses.pointer("/0/state"), Some(&json!("null")));
    assert_eq!(
        statuses.pointer("/1/value/actorStatusType/value"),
        Some(&json!("FixtureStatus"))
    );
    let triggers = statuses
        .pointer("/1/value/statusEffectTriggers/value")
        .ok_or("effect triggers")?;
    let trigger = triggers.pointer("/0/value").ok_or("derived trigger")?;
    assert_eq!(
        trigger.pointer("/statusEffectType/value"),
        Some(&json!("FixtureEffect"))
    );
    scalar(trigger, "triggerMinThreshold", -0.0);
    scalar(trigger, "triggerMaxThreshold", 1.0);
    let curve = trigger.pointer("/value/value").ok_or("effect value")?;
    assert_eq!(
        curve.pointer("/sourceType/value"),
        Some(&json!("StatusEffectDamageNonLinear"))
    );
    scalar(curve, "baseDamage", 0.5);
    scalar(curve, "minDamage", 0.1);
    scalar(curve, "damageFalloff", 1.0);
    assert_eq!(triggers.pointer("/1/state"), Some(&json!("null")));
    assert_eq!(
        triggers.pointer("/2/value/value/value/baseDamage/state"),
        Some(&json!("absent"))
    );
    assert_eq!(
        triggers.pointer("/3/value/value/state"),
        Some(&json!("null"))
    );
    Ok(())
}

fn scalar(owner: &Value, field: &str, expected: f32) {
    let bits = format!("{:08x}", expected.to_bits());
    assert_eq!(
        owner.pointer(&format!("/{field}/value/rawBits")),
        Some(&json!(bits)),
        "{field}"
    );
    assert_eq!(
        owner.pointer(&format!("/{field}/containsEncryptedSource")),
        Some(&json!(true)),
        "{field}"
    );
}
