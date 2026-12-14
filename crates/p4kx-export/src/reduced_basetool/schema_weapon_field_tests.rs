// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::mem;

use p4kx_extraction::SourceValueState;
use serde_json::{Value, json};

use super::basetool_catalog_schema;
use super::tests::fixture;
use crate::reduced_basetool::cell::Cell;

type TestResult = Result<(), Box<dyn Error>>;

fn present<T>(value: T) -> Cell<T> {
    Cell {
        state: SourceValueState::Present,
        value: Some(value),
        contains_encrypted_source: Some(false),
    }
}

fn absent() -> Value {
    json!({"state": "absent", "value": null, "containsEncryptedSource": null})
}

#[test]
fn accepts_legacy_tag_only_rows_and_unknown_alternatives() -> TestResult {
    let mut document = fixture()?;
    document["catalog"]["source"]["toolVersion"] = json!("0.5.1");
    let projections = &mut document["catalog"]["projections"];
    projections["weaponCombatBases"]["rows"] = json!([
        {"model": present(json!({"type": "charge"}))},
        {"model": present(json!({"type": "burst"}))},
        {"model": present(json!({"type": "conditional"}))},
        {"model": present(json!({"type": "future", "values": []}))},
        {"model": absent()}
    ]);
    projections["weaponProjectileAmmoSelections"]["rows"] = json!([
        {"selection": present(json!({"type": "otherMagazineRoute"}))},
        {"selection": present(json!({"type": "otherMagazineRoute",
            "directAmmoRecordIndex": present(7), "linkedAmmoRecordIndex": present(8),
            "magazineRecordIndex": present(5)}))},
        {"selection": present(json!({"type": "otherMagazineRoute", "reason": "future"}))},
        {"selection": present(json!({"type": "future", "reason": {}}))},
        {"selection": absent()}
    ]);
    jsonschema::validator_for(&basetool_catalog_schema())?
        .validate(&document)
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[test]
fn validates_optional_mode_values_and_nullable_children() -> TestResult {
    let mut document = fixture()?;
    let scalar = present(json!({"type": "f32", "finite": 0.0}));
    let child = json!({"weaponAction": present(0), "actionSourceValueOrdinal": present("17")});
    let charge = json!({
        "weaponAction": absent(), "actionSourceValueOrdinal": null,
        "chargeTime": scalar, "cooldownTime": absent(),
        "interpolateChargeBonus": present(false), "fireOnlyOnFullCharge": present(true),
        "maxChargeModifier": present(json!({"damageMultiplier": scalar}))
    });
    let conditional = json!({
        "conditionalWeaponActions": present(json!([present(child), absent()])),
        "defaultWeaponAction": absent(), "defaultActionSourceValueOrdinal": null
    });
    let burst = json!({
        "shotCount": present(0), "cooldownTime": scalar, "fireRateRpm": absent(),
        "projectilesPerDischarge": null, "launcherDamageMultiplier": null,
        "projectileOutcome": {"type": "projectileUnavailable"}
    });
    let nominal = json!({
        "shotCount": absent(), "cooldownTime": scalar, "fireRateRpm": present(0),
        "projectilesPerDischarge": present(0), "launcherDamageMultiplier": scalar,
        "nominalFlightDistance": present(json!({"type": "f64", "finite": null, "nonFinite": "positiveInfinity"})),
        "damage": absent()
    });
    document["catalog"]["projections"]["weaponCombatBases"]["rows"] = json!([
        {"model": present(json!({"type": "charge", "values": charge}))},
        {"model": present(json!({"type": "conditional", "values": conditional}))},
        {"model": present(json!({"type": "burst", "values": burst}))},
        {"model": present(json!({"type": "burst", "values": nominal}))}
    ]);
    check(
        &mut document,
        "weaponCombatBases",
        [
            ("0/model/value/values", Value::Null),
            ("0/model/value/values/chargeTime/value/finite", json!("0")),
            ("0/model/value/values/weaponAction/value", json!(0)),
            ("0/model/value/values/fireOnlyOnFullCharge/value", json!(0)),
            (
                "0/model/value/values/maxChargeModifier/value/damageMultiplier/containsEncryptedSource",
                json!(1),
            ),
            (
                "1/model/value/values/conditionalWeaponActions/value/0/value/actionSourceValueOrdinal/value",
                json!(17),
            ),
            (
                "1/model/value/values/defaultWeaponAction/state",
                json!("missing"),
            ),
            ("2/model/value/values/shotCount/value", json!(-1)),
            ("2/model/value/values/projectileOutcome/type", json!(2)),
            (
                "3/model/value/values/nominalFlightDistance/value/finite",
                json!(3.0),
            ),
            ("3/model/value/values/projectilesPerDischarge", Value::Null),
        ],
    )
}

#[test]
fn validates_optional_declaration_details_and_attachment_coverage() -> TestResult {
    let mut document = fixture()?;
    let mount = json!({
        "port": {"ownerRecordIndex": 3, "componentOrdinal": 1, "portOrdinal": 0},
        "portName": present("fixture"),
        "attachmentGuid": present("12345678-0000-0000-0000-000000000001"),
        "magazineRecordIndex": present(5), "ammoRecordIndex": absent()
    });
    let declaration = json!({
        "type": "otherMagazineRoute", "reason": "attachmentMagazine",
        "shouldIgnorePrimaryAmmoContainer": present(false),
        "secondaryMagazines": present([present(json!({"conditionState": "absent"}))]),
        "defaultAttachments": [mount], "defaultAttachmentsComplete": false
    });
    document["catalog"]["projections"]["weaponProjectileAmmoSelections"]["rows"] = json!([
        {"selection": present(declaration)},
        {"selection": present(json!({"type": "otherMagazineRoute", "reason": "agreeingAlternatives",
            "directAmmoRecordIndex": present(7), "linkedAmmoRecordIndex": present(7),
            "magazineRecordIndex": present(5), "ammoRecordIndex": present(7)}))}
    ]);
    check(
        &mut document,
        "weaponProjectileAmmoSelections",
        [
            ("0/selection/value/reason", json!(false)),
            ("0/selection/value/defaultAttachments", json!({})),
            (
                "0/selection/value/defaultAttachments/0/port/portOrdinal",
                json!("0"),
            ),
            (
                "0/selection/value/defaultAttachments/0/attachmentGuid/value",
                json!("bad"),
            ),
            (
                "0/selection/value/defaultAttachmentsComplete",
                json!("false"),
            ),
            (
                "0/selection/value/secondaryMagazines/value/0/value/conditionState",
                json!(4),
            ),
            (
                "0/selection/value",
                json!({"type": "otherMagazineRoute", "defaultAttachments": []}),
            ),
            (
                "0/selection/value",
                json!({"type": "otherMagazineRoute", "defaultAttachmentsComplete": true}),
            ),
            ("1/selection/value/directAmmoRecordIndex/value", json!(-1)),
        ],
    )
}

fn check(
    document: &mut Value,
    table: &str,
    mutations: impl IntoIterator<Item = (&'static str, Value)>,
) -> TestResult {
    let validator = jsonschema::validator_for(&basetool_catalog_schema())?;
    validator
        .validate(document)
        .map_err(|error| error.to_string())?;
    for (field, invalid) in mutations {
        let path = format!("/catalog/projections/{table}/rows/{field}");
        let original = mem::replace(
            document.pointer_mut(&path).ok_or("schema fixture")?,
            invalid,
        );
        assert!(!validator.is_valid(document), "invalid {path}");
        *document.pointer_mut(&path).ok_or("schema fixture")? = original;
    }
    Ok(())
}
