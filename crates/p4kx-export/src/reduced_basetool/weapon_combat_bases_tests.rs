// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::path::Path;

use p4kx_extraction::Archive;
use p4kx_testkit::{ArchiveBuilder, TestEntry};
use serde_json::{Value, json};

use super::{RecordTargets, ReducedError, StagedCatalogRows};
use crate::catalog_queries::equipment::WeaponModeKind;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use crate::reduced_basetool::selected_texts::SelectedTexts;
use crate::reduced_basetool::{ammo_definitions, item_definitions, weapon_actions};

#[path = "weapon_combat_bases_fixture.rs"]
mod fixture;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

#[test]
fn reduced_modes_join_original_children_and_preserve_unavailable_values() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let path = scratch.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", fixture::database()).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let (combat, actions) = stage(&parsed, scratch.path())?;
    let rows = combat
        .get("rows")
        .and_then(Value::as_array)
        .ok_or("combat rows")?;
    let [
        missing,
        burst,
        charge,
        conditional,
        unselected,
        children @ ..,
    ] = rows.as_slice()
    else {
        return Err("every root slot survives in order".into());
    };
    assert_eq!(
        missing.pointer("/model/value/type"),
        Some(&json!("actionUnavailable"))
    );
    assert_eq!(children.len(), 5, "distinct projected descendants");
    check_sdk(&parsed, burst)?;
    check_burst(burst, 3)?;
    check_unselected(unselected)?;
    check_charge(charge, children)?;
    check_condition(conditional, children, &actions)?;
    let text = serde_json::to_string(&combat)?;
    for omitted in ["sourceUsesRefs", "sourceSetComplete", "rawBits", "authored"] {
        assert!(!text.contains(omitted), "reduced combat omits {omitted}");
    }
    Ok(())
}

fn check_sdk(parsed: &ParsedCatalogQueries<'_>, row: &Value) -> TestResult {
    let owner = row
        .pointer("/ownerRecordIndex/value")
        .and_then(Value::as_u64)
        .ok_or("physical owner")?;
    let owner = u32::try_from(owner)?;
    parsed.with_weapon_combat_bases(owner, None, |snapshot| -> TestResult {
        let [source] = snapshot.rows() else {
            return Err("one canonical owner".into());
        };
        let expected = [
            "actionUnavailable",
            "burst",
            "charge",
            "conditional",
            "burst",
        ];
        assert_eq!(
            source.combat_bases.len(),
            expected.len(),
            "canonical root slots only"
        );
        for (index, (mode, kind)) in source.combat_bases.iter().zip(expected).enumerate() {
            assert_eq!(mode.mode_index().value(), Some(&u32::try_from(index)?));
            assert_eq!(mode.formula_version(), 2);
            let model = mode.model().value().ok_or("canonical model")?;
            assert_eq!(
                serde_json::to_value(model)?,
                json!({"type":kind}),
                "unchanged canonical model"
            );
        }
        Ok(())
    })??;
    parsed.with_weapon_sources(owner, None, |snapshot| -> TestResult {
        let [source] = snapshot.rows() else {
            return Err("one canonical source".into());
        };
        let [component] = source.weapon_actions.as_slice() else {
            return Err("one component".into());
        };
        for action in component.action_nodes() {
            if action.mode_kind() == WeaponModeKind::Burst {
                assert!(
                    action.combat_inputs().is_none(),
                    "SDK inputs cover only direct single and rapid actions"
                );
            }
        }
        Ok(())
    })?
}

fn stage(parsed: &ParsedCatalogQueries<'_>, scratch: &Path) -> TestResult<(Value, Value)> {
    let items = item_definitions::collect(
        parsed,
        scratch,
        None,
        &mut SelectedTexts::default(),
        &RecordTargets::default(),
    )?;
    let (_, ammo) = ammo_definitions::collect(parsed, scratch, None)?;
    let mut modes = StagedCatalogRows::new(scratch, None);
    let mut actions = StagedCatalogRows::new(scratch, None);
    let summary = parsed.visit_combined_weapons(
        CatalogRecordSelection::All,
        None,
        |index, snapshot| -> Result<(), ReducedError> {
            for owner in snapshot.rows() {
                for weapon in &owner.actions {
                    weapon_actions::append(&mut actions, index, weapon, None)?;
                }
                super::append(&mut modes, index, owner, &items.targets, &ammo, None)?;
            }
            Ok(())
        },
    )?;
    Ok((
        serde_json::to_value(modes.finish(summary.availability())?)?,
        serde_json::to_value(actions.finish(summary.availability())?)?,
    ))
}

fn values<'read>(row: &'read Value, kind: &str) -> TestResult<&'read Value> {
    assert_eq!(
        row.pointer("/model/value/type").and_then(Value::as_str),
        Some(kind)
    );
    assert_eq!(row.get("formulaVersion"), Some(&json!(2)));
    assert_eq!(row.pointer("/componentOrdinal/value"), Some(&json!(1)));
    row.pointer("/model/value/values")
        .ok_or_else(|| "mode values".into())
}

fn check_burst(row: &Value, shots: u8) -> TestResult {
    let inputs = values(row, "burst")?;
    assert!(
        row.pointer("/ammunitionRecordIndex/value")
            .is_some_and(Value::is_u64)
    );
    assert_eq!(inputs.pointer("/shotCount/value"), Some(&json!(shots)));
    assert_eq!(
        inputs.pointer("/shotCount/containsEncryptedSource"),
        Some(&json!(true))
    );
    assert_eq!(
        inputs.pointer("/cooldownTime/value/finite"),
        Some(&json!(0.75))
    );
    assert_eq!(inputs.pointer("/fireRateRpm/value"), Some(&json!(120)));
    assert_eq!(
        inputs.pointer("/projectilesPerDischarge/value"),
        Some(&json!(2))
    );
    assert_eq!(
        inputs.pointer("/launcherDamageMultiplier/value/finite"),
        Some(&json!(0.5))
    );
    assert_eq!(
        inputs.pointer("/nominalFlightDistance/value/finite"),
        Some(&json!(25.0))
    );
    for (field, expected) in [("perProjectile", 3.0), ("alpha", 6.0), ("nominalDps", 12.0)] {
        let path = format!("/damage/value/{field}/energy");
        let channel = inputs.pointer(&path).ok_or("sourced nominal channel")?;
        assert_eq!(
            channel.pointer("/value/finite"),
            Some(&json!(expected)),
            "one discharge for {shots} shots"
        );
        assert_eq!(channel.get("containsEncryptedSource"), Some(&json!(true)));
    }
    Ok(())
}

fn check_unselected(row: &Value) -> TestResult {
    let inputs = values(row, "burst")?;
    assert_eq!(inputs.pointer("/shotCount/value"), Some(&json!(0)));
    assert_eq!(inputs.pointer("/fireRateRpm/value"), Some(&json!(120)));
    assert_eq!(
        inputs.pointer("/projectileOutcome/type"),
        Some(&json!("ammoSelectionUnavailable"))
    );
    assert_eq!(
        inputs.pointer("/projectilesPerDischarge/value"),
        Some(&json!(2))
    );
    assert_eq!(
        row.get("ammunitionRecordIndex"),
        Some(&Value::Null),
        "no proved physical target"
    );
    assert!(inputs.get("damage").is_none(), "no selected ammunition");
    Ok(())
}

fn check_charge(row: &Value, children: &[Value]) -> TestResult {
    let inputs = values(row, "charge")?;
    assert_eq!(
        inputs.pointer("/chargeTime/value/finite"),
        Some(&json!(2.25))
    );
    assert_eq!(
        inputs.pointer("/cooldownTime/state"),
        Some(&json!("absent"))
    );
    assert_eq!(
        inputs.pointer("/fireOnlyOnFullCharge/value"),
        Some(&json!(false))
    );
    let multiplier = inputs
        .pointer("/maxChargeModifier/value/damageMultiplier")
        .ok_or("authored modifier")?;
    assert_eq!(multiplier.pointer("/value/finite"), Some(&json!(0.0)));
    assert_eq!(
        multiplier.get("containsEncryptedSource"),
        Some(&json!(true))
    );
    assert!(
        inputs.get("damage").is_none(),
        "charge timing is a separate input"
    );
    let child = resolve(row, inputs.get("actionSourceValueOrdinal"), children)?;
    assert_eq!(
        values(child, "nominalBullet")?.pointer("/damage/value/alpha/energy/value/finite"),
        Some(&json!(6.0))
    );
    Ok(())
}

fn check_condition(row: &Value, children: &[Value], actions: &Value) -> TestResult {
    let inputs = values(row, "conditional")?;
    let branches = inputs
        .pointer("/conditionalWeaponActions/value")
        .and_then(Value::as_array)
        .ok_or("branches")?;
    let [first, empty, nested] = branches.as_slice() else {
        return Err("original branch positions".into());
    };
    assert_eq!(
        empty.pointer("/value/weaponAction/state"),
        Some(&json!("null"))
    );
    assert_eq!(
        empty.pointer("/value/actionSourceValueOrdinal"),
        Some(&Value::Null)
    );
    let direct = resolve(
        row,
        first.pointer("/value/actionSourceValueOrdinal"),
        children,
    )?;
    let fallback = resolve(row, inputs.get("defaultActionSourceValueOrdinal"), children)?;
    assert_ne!(
        direct.get("actionSourceValueOrdinal"),
        fallback.get("actionSourceValueOrdinal")
    );
    for child in [direct, fallback] {
        assert_eq!(
            values(child, "nominalBullet")?.pointer("/fireRateRpm/value"),
            Some(&json!(120))
        );
    }
    let index = first
        .pointer("/value/weaponAction/value")
        .and_then(Value::as_u64)
        .ok_or("local action index")?;
    assert_eq!(
        actions.pointer(&format!("/rows/0/actionNodes/{index}/sourceValueOrdinal")),
        direct.get("actionSourceValueOrdinal"),
        "the branch resolves to its exact occurrence",
    );
    let dynamic = resolve(
        row,
        nested.pointer("/value/actionSourceValueOrdinal"),
        children,
    )?;
    let inner = values(dynamic, "conditional")?;
    assert_eq!(
        inner.pointer("/conditionalWeaponActions/value"),
        Some(&json!([]))
    );
    check_burst(
        resolve(
            dynamic,
            inner.get("defaultActionSourceValueOrdinal"),
            children,
        )?,
        5,
    )
}

fn resolve<'read>(
    parent: &Value,
    ordinal: Option<&Value>,
    rows: &'read [Value],
) -> TestResult<&'read Value> {
    let ordinal = ordinal.ok_or("child ordinal")?;
    let mut matches = rows.iter().filter(|row| {
        row.get("modeIndex") == parent.get("modeIndex")
            && row.get("actionSourceValueOrdinal") == Some(ordinal)
    });
    let child = matches
        .next()
        .ok_or("a matching occurrence in the original mode")?;
    assert!(matches.next().is_none(), "exactly one matching child");
    Ok(child)
}
