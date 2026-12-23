// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::Archive;
use p4kx_testkit::{ArchiveBuilder, TestEntry, test_key};
use serde_json::Value;

use super::collect;
use crate::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

#[path = "weapon_actions_fixture.rs"]
mod fixture;

fn table(ranges: fixture::Ranges) -> TestResult<Value> {
    let scratch = tempfile::tempdir()?;
    let path = scratch.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", fixture::database(ranges)).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(test_key()))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    Ok(serde_json::to_value(collect(
        &session.parsed(None)?,
        scratch.path(),
        None,
    )?)?)
}

#[test]
fn weapon_actions_keep_authored_rates_beams_and_tractor_ranges_at_their_physical_slots()
-> TestResult {
    let table = table(fixture::Ranges::Present)?;
    let rows = table
        .get("rows")
        .and_then(Value::as_array)
        .ok_or("weapon rows")?;
    let [primary, secondary] = rows.as_slice() else {
        return Err("both physical weapon components".into());
    };
    for (row, position) in [(primary, 0), (secondary, 1)] {
        assert_eq!(
            row.pointer("/ownerRecordIndex/value"),
            Some(&Value::from(0))
        );
        assert_eq!(
            row.pointer("/componentOrdinal/value"),
            Some(&Value::from(position))
        );
        assert_eq!(
            row.pointer("/ownerGuid/containsEncryptedSource"),
            Some(&Value::Bool(true))
        );
    }
    verify_regeneration_and_nested_spin(primary, secondary)?;
    verify_fire_rates(primary, secondary)?;
    verify_tool_actions(secondary)?;
    verify_tractor(primary)?;
    verify_beam_and_aim(primary)
}

#[path = "weapon_sequence_tests.rs"]
mod sequence_tests;

fn verify_tool_actions(row: &Value) -> TestResult {
    for (index, kind, field, expected) in [
        (
            1,
            "mining",
            "scanningAlwaysActive/value",
            Value::Bool(false),
        ),
        (
            2,
            "gatheringBeam",
            "collectionRate/value/finite",
            Value::from(2.5),
        ),
        (
            3,
            "healingBeam",
            "mSCUPerSec/value/finite",
            Value::from(0.5),
        ),
        (
            4,
            "salvageRepair",
            "maxHealthRepairRate/value/finite",
            Value::from(0.0),
        ),
    ] {
        let node = action(row, row, &format!("/fireActions/value/{index}/value"))?;
        assert_eq!(
            node.pointer("/kind/type").and_then(Value::as_str),
            Some(kind)
        );
        assert_eq!(
            node.pointer(&format!("/kind/value/{field}")),
            Some(&expected)
        );
        assert!(node.pointer("/kind/value/fireRate").is_none());
        assert!(node.pointer("/kind/value/damagePerSecond").is_none());
        assert!(node.pointer("/kind/value/authored").is_none());
    }
    let healing = action(row, row, "/fireActions/value/3/value")?;
    assert_eq!(
        healing
            .pointer("/kind/value/hitType/value")
            .and_then(Value::as_str),
        Some("Heal")
    );
    assert_eq!(
        healing
            .pointer("/kind/value/healingMode/state")
            .and_then(Value::as_str),
        Some("absent")
    );
    assert_eq!(
        healing.pointer("/kind/value/mSCUPerSec/containsEncryptedSource"),
        Some(&Value::Bool(true))
    );
    Ok(())
}

fn verify_regeneration_and_nested_spin(primary: &Value, secondary: &Value) -> TestResult {
    let regen = primary
        .pointer("/weaponRegenConsumerParams/value")
        .ok_or("energy weapon")?;
    for (name, expected) in [
        ("initialRegenPerSec", 0.0),
        ("maxRegenPerSec", 1.0),
        ("requestedRegenPerSec", 2.0),
        ("maxAmmoLoad", 3.0),
        ("requestedAmmoLoad", 4.0),
        ("regenerationCooldown", 5.0),
        ("regenerationCostPerBullet", 6.0),
    ] {
        assert_eq!(
            regen.pointer(&format!("/{name}/value/finite")),
            Some(&Value::from(expected))
        );
    }
    assert_eq!(
        secondary.pointer("/weaponRegenConsumerParams/state"),
        Some(&Value::from("null"))
    );
    assert_eq!(
        secondary.pointer("/weaponRegenConsumerParams/value"),
        Some(&Value::Null)
    );
    let parallel = action(primary, primary, "/fireActions/value/2/value")?;
    let rapid = action(primary, parallel, "/kind/value/weaponActions/value/2/value")?;
    let value = rapid.pointer("/kind/value").ok_or("nested rapid")?;
    assert_eq!(
        value.pointer("/fireDuringSpinUp/value"),
        Some(&Value::Bool(false))
    );
    assert_eq!(
        value.pointer("/spinUpTime/value/finite"),
        Some(&Value::from(0.5))
    );
    assert_eq!(
        value.pointer("/spinDownTime/value/finite"),
        Some(&Value::from(0.75))
    );
    Ok(())
}

fn verify_fire_rates(primary: &Value, secondary: &Value) -> TestResult {
    for (row, node_slot, kind, rate) in [
        (primary, "/fireActions/value/0/value", "rapid", 540),
        (secondary, "/fireActions/value/0/value", "burst", 60),
    ] {
        let node = action(row, row, node_slot)?;
        assert_eq!(
            node.pointer("/kind/type").and_then(Value::as_str),
            Some(kind)
        );
        assert_eq!(
            node.pointer("/kind/value/fireRate/value"),
            Some(&Value::from(rate))
        );
        assert_eq!(
            node.pointer("/kind/value/fireRateUnit")
                .and_then(Value::as_str),
            Some("dischargesPerMinute")
        );
        assert_eq!(
            node.pointer("/kind/value/heatPerShot/value/finite"),
            Some(&Value::from(1.25))
        );
        assert!(node.pointer("/kind/value/launchParams").is_none());
        assert!(
            node.pointer("/sourceValueOrdinal/value")
                .is_some_and(Value::is_string)
        );
    }
    Ok(())
}

fn verify_tractor(primary: &Value) -> TestResult {
    let toggle = action(primary, primary, "/fireActions/value/1/value")?;
    assert_eq!(
        toggle.pointer("/kind/type").and_then(Value::as_str),
        Some("toggle")
    );
    let tractor = action(primary, toggle, "/kind/value/weaponAction/value")?;
    assert_eq!(
        tractor.pointer("/kind/type").and_then(Value::as_str),
        Some("tractorBeam")
    );
    for (field, number) in [
        ("minForce", 100.0),
        ("maxForce", 5000.0),
        ("minDistance", 1.0),
        ("maxDistance", 100.0),
        ("fullStrengthDistance", 33.0),
        ("maxVolume", 12.0),
    ] {
        assert_eq!(
            tractor
                .pointer(&format!("/kind/value/{field}/value/finite"))
                .and_then(Value::as_f64),
            Some(number)
        );
    }
    assert!(tractor.pointer("/kind/value/maxAngle").is_none());
    assert!(tractor.pointer("/kind/value/authored").is_none());
    Ok(())
}

#[test]
fn reduced_beam_ranges_retain_their_units_and_states() -> TestResult {
    for (ranges, expected) in [
        (fixture::Ranges::Present, [Some(0.0), Some(23.5)]),
        (fixture::Ranges::Absent, [None, None]),
    ] {
        let data = table(ranges)?;
        let primary = data.pointer("/rows/0").ok_or("primary component")?;
        let parallel = action(primary, primary, "/fireActions/value/2/value")?;
        let beam = action(primary, parallel, "/kind/value/weaponActions/value/0/value")?;
        let params = beam.pointer("/kind/value").ok_or("beam fields")?;
        for (field, number) in ["fullDamageRange", "zeroDamageRange"]
            .into_iter()
            .zip(expected)
        {
            assert_eq!(
                params.get(format!("{field}Unit")).and_then(Value::as_str),
                Some("metres")
            );
            let cell = params.get(field).ok_or("missing range cell")?;
            if let Some(value) = number {
                assert_eq!(cell.get("state").and_then(Value::as_str), Some("present"));
                assert_eq!(
                    cell.pointer("/value/finite").and_then(Value::as_f64),
                    Some(value)
                );
                assert_eq!(
                    cell.get("containsEncryptedSource"),
                    Some(&Value::Bool(true))
                );
            } else {
                assert_eq!(cell.get("state").and_then(Value::as_str), Some("absent"));
                assert_eq!(cell.get("value"), Some(&Value::Null));
            }
        }
    }
    Ok(())
}

#[test]
fn invalid_beam_range_cannot_be_published_as_absent() -> TestResult {
    let Err(error) = table(fixture::Ranges::WrongType) else {
        return Err("unreadable range was published".into());
    };
    assert!(matches!(
        error.downcast_ref::<super::ReducedError>(),
        Some(super::ReducedError::IncompleteScope(super::PATH))
    ));
    Ok(())
}

fn verify_beam_and_aim(primary: &Value) -> TestResult {
    let parallel = action(primary, primary, "/fireActions/value/2/value")?;
    assert_eq!(
        parallel.pointer("/kind/type").and_then(Value::as_str),
        Some("parallel")
    );
    assert_eq!(
        parallel
            .pointer("/kind/value/weaponActions/value/1/state")
            .and_then(Value::as_str),
        Some("null")
    );
    let beam = action(primary, parallel, "/kind/value/weaponActions/value/0/value")?;
    assert_eq!(
        beam.pointer("/kind/type").and_then(Value::as_str),
        Some("beam")
    );
    assert_eq!(
        beam.pointer("/kind/value/hitType/value")
            .and_then(Value::as_str),
        Some("Laser")
    );
    assert_eq!(
        beam.pointer("/kind/value/damagePerSecond/value/value/energy/value/finite")
            .and_then(Value::as_f64),
        Some(12.5)
    );
    assert_eq!(
        beam.pointer("/kind/value/damagePerSecond/value/value/distortion/state")
            .and_then(Value::as_str),
        Some("absent")
    );
    assert_eq!(
        action(primary, primary, "/aimAction/value")?
            .pointer("/kind/type")
            .and_then(Value::as_str),
        Some("aim")
    );
    Ok(())
}

fn action<'a>(row: &'a Value, parent: &Value, slot: &str) -> TestResult<&'a Value> {
    let target = parent
        .pointer(slot)
        .and_then(Value::as_u64)
        .ok_or("local action link")?;
    row.get("actionNodes")
        .and_then(Value::as_array)
        .and_then(|nodes| {
            usize::try_from(target)
                .ok()
                .and_then(|index| nodes.get(index))
        })
        .ok_or_else(|| "the local node must resolve within its component".into())
}
