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
    document["catalog"]["configurations"]["weaponActions"]["rows"] = json!([{
        "actionNodes": [
            {"kind": {"type": "beam", "value": {
                "hitType": absent(), "damagePerSecond": absent(),
                "damagePerSecondUnit": "damagePointsPerSecond"
            }}},
            {"kind": {"type": "future", "value": []}}
        ]
    }]);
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
fn validates_beam_range_cells_and_units_on_action_nodes() -> TestResult {
    let mut document = fixture()?;
    let zero = present(json!({"type": "f32", "finite": 0.0}));
    let unreadable = json!({"state": "unreadable", "value": null, "containsEncryptedSource": true});
    let beam = |full: Value, cutoff: Value| {
        json!({"kind": {"type": "beam", "value": {
            "hitType": present("Laser"),
            "damagePerSecond": present(json!({"sourceType": absent(), "type": "base"})),
            "damagePerSecondUnit": "damagePointsPerSecond",
            "fullDamageRange": full, "fullDamageRangeUnit": "metres",
            "zeroDamageRange": cutoff, "zeroDamageRangeUnit": "metres"
        }}})
    };
    document["catalog"]["configurations"]["weaponActions"]["rows"] = json!([{
        "actionNodes": [beam(json!(zero), unreadable), beam(absent(), absent())]
    }]);
    let mut invalid = vec![
        ("0/actionNodes/0/kind", json!({"type": "beam"})),
        ("0/actionNodes/0/kind/value/hitType/value", json!(1)),
        ("0/actionNodes/0/kind/value/damagePerSecond", json!(0)),
        (
            "0/actionNodes/0/kind/value/damagePerSecondUnit",
            json!("metres"),
        ),
        (
            "0/actionNodes/0/kind/value/fullDamageRange/value/type",
            json!("f64"),
        ),
        (
            "0/actionNodes/0/kind/value/fullDamageRangeUnit",
            json!("km"),
        ),
        ("0/actionNodes/0/kind/value/zeroDamageRange/value", json!(0)),
        (
            "0/actionNodes/0/kind/value/zeroDamageRangeUnit",
            Value::Null,
        ),
        ("0/actionNodes/1/kind/value/zeroDamageRange", Value::Null),
    ];
    for field in [
        "fullDamageRange",
        "fullDamageRangeUnit",
        "zeroDamageRange",
        "zeroDamageRangeUnit",
    ] {
        let mut partial = beam(absent(), absent());
        partial["kind"]["value"]
            .as_object_mut()
            .ok_or("beam object")?
            .remove(field)
            .ok_or("beam range property")?;
        invalid.push(("0/actionNodes/0", partial));
    }
    check(&mut document, "configurations/weaponActions", invalid)
}

#[test]
fn sequence_timing_is_typed_and_additive_as_a_set() -> TestResult {
    let mut document = fixture()?;
    let link = json!({"weaponAction": present(0)});
    let mut entry = link.clone();
    entry["actionSourceValueOrdinal"] = json!(present("17"));
    let legacy = entry.clone();
    entry["delay"] = json!(present(json!({"type": "f32", "finite": 750.0})));
    entry["unit"] = json!(present("RPM"));
    entry["repetitions"] = json!(present(-1));
    let entries = present(json!([
        present(&entry),
        present(legacy),
        present(link),
        absent()
    ]));
    document["catalog"]["configurations"]["weaponActions"]["rows"] = json!([{
        "actionNodes": [{"kind": {"type": "sequence", "value": {
            "mode": present("Looping"), "sequenceEntries": entries
        }}}]
    }]);
    let mut partial = entry.clone();
    partial.as_object_mut().ok_or("entry")?.remove("unit");
    entry
        .as_object_mut()
        .ok_or("entry")?
        .remove("actionSourceValueOrdinal");
    check(
        &mut document,
        "configurations/weaponActions",
        [
            ("0/actionNodes/0/kind/value/mode/value", json!(1)),
            (
                "0/actionNodes/0/kind/value/sequenceEntries/value/0/value",
                entry,
            ),
            (
                "0/actionNodes/0/kind/value/sequenceEntries/value/0/value",
                partial,
            ),
            (
                "0/actionNodes/0/kind/value/sequenceEntries/value/0/value/delay/value",
                json!(750),
            ),
            (
                "0/actionNodes/0/kind/value/sequenceEntries/value/0/value/unit/value",
                json!(1),
            ),
            (
                "0/actionNodes/0/kind/value/sequenceEntries/value/0/value/repetitions/value",
                json!(2_147_483_648_i64),
            ),
            (
                "0/actionNodes/0/kind/value/sequenceEntries/value/0/value/weaponAction/value",
                json!(-1),
            ),
        ],
    )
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
        "projections/weaponCombatBases",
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

fn declaration_fixture() -> Result<Value, Box<dyn Error>> {
    let mut document = fixture()?;
    let mount = json!({
        "port": {"ownerRecordIndex": 3, "componentOrdinal": 1, "portOrdinal": 0},
        "portName": present("fixture"),
        "attachmentGuid": present("12345678-0000-0000-0000-000000000001"),
        "magazineRecordIndex": present(5), "ammoRecordIndex": present(7),
        "declaredContainer": {"type": "secondary", "slotIndex": 0}
    });
    let declaration = json!({
        "type": "otherMagazineRoute", "reason": "attachmentMagazine",
        "shouldIgnorePrimaryAmmoContainer": present(false),
        "secondaryMagazines": present([present(json!({"conditionState": "absent"}))]),
        "defaultAttachments": [mount], "defaultAttachmentsComplete": false,
        "unplacedAttachments": [{
            "portName": present("undeclared"), "entityClassName": present("missing"),
            "entityClassReference": null, "reasons": ["undeclaredPort", "unknownEntity"]
        }]
    });
    document["catalog"]["projections"]["weaponProjectileAmmoSelections"]["rows"] = json!([
        {"selection": present(declaration)},
        {"selection": present(json!({"type": "otherMagazineRoute", "reason": "agreeingAlternatives",
            "directAmmoRecordIndex": present(7), "linkedAmmoRecordIndex": present(7),
            "magazineRecordIndex": present(5), "ammoRecordIndex": present(7)}))}
    ]);
    Ok(document)
}

#[test]
fn validates_placement_reasons_and_exact_container_matches() -> TestResult {
    check(
        &mut declaration_fixture()?,
        "projections/weaponProjectileAmmoSelections",
        [
            (
                "0/selection/value/defaultAttachments/0/declaredContainer",
                json!({"type": "secondary"}),
            ),
            (
                "0/selection/value/defaultAttachments/0/declaredContainer",
                json!({"type": "secondary", "slotIndex": -1}),
            ),
            (
                "0/selection/value/defaultAttachments/0/declaredContainer",
                json!({"type": "primary", "slotIndex": 0}),
            ),
            (
                "0/selection/value/defaultAttachments/0/declaredContainer",
                json!({"type": "other"}),
            ),
            ("0/selection/value/defaultAttachmentsComplete", json!(true)),
            ("0/selection/value/unplacedAttachments", json!([])),
            ("0/selection/value/unplacedAttachments/0/reasons", json!([])),
            (
                "0/selection/value/unplacedAttachments/0/reasons",
                json!(["other"]),
            ),
            (
                "0/selection/value/unplacedAttachments/0/reasons",
                json!(["unknownEntity", "unknownEntity"]),
            ),
            (
                "0/selection/value/unplacedAttachments/0/entityClassReference",
                json!(present("bad")),
            ),
        ],
    )
}

#[test]
fn validates_optional_declaration_details_and_attachment_coverage() -> TestResult {
    check(
        &mut declaration_fixture()?,
        "projections/weaponProjectileAmmoSelections",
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
        let path = format!("/catalog/{table}/rows/{field}");
        let original = mem::replace(
            document.pointer_mut(&path).ok_or("schema fixture")?,
            invalid,
        );
        assert!(!validator.is_valid(document), "invalid {path}");
        *document.pointer_mut(&path).ok_or("schema fixture")? = original;
    }
    Ok(())
}
