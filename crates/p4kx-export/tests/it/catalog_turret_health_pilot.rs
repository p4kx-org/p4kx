// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ProvenanceMode,
};
use p4kx_export::{CatalogOptions, CatalogPublicationMode, build_catalog};
use p4kx_extraction::SourceValueState;
use p4kx_testkit::{DataForgeBuilder, TestEntity, TestInstance, TestStruct, TestType, TestValue};
use serde_json::{Value, json};

use super::{BASE, COMPONENT_ROWS, MODIFIER, OWNER, OWNER_PATH, TURRET, export};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::health_origin_assertions as proof;

const PILOT: &str = "allowVehiclePilot";
const REMOTE: &str = "SCItemTurretRemoteParams";
const UNRELATED: &str = "FixtureUnrelatedRemoteTurret";
const SIBLING: &str = "fixtureRemoteSibling";

#[test]
fn turret_pilot_access_keeps_original_values_and_pointer_evidence() -> TestResult {
    let fixture = database(REMOTE, true, &[Some(true), Some(false), None]);
    for (origin, encrypted) in [(DcbOrigin::Plain, false), (DcbOrigin::Encrypted, true)] {
        let catalog = export(&fixture, origin, None)?;
        let [enabled, disabled, null] = proof::rows(&catalog, COMPONENT_ROWS)? else {
            return Err("all original physical turret slots".into());
        };
        check_flag(enabled, true, encrypted)?;
        check_flag(disabled, false, encrypted)?;
        let null = proof::cell(null, PILOT, "null")?;
        assert_eq!(
            null["containsEncryptedSource"], encrypted,
            "the null pointer has its own origin"
        );
        proof::closure(&catalog)?;
    }
    Ok(())
}

#[test]
fn turret_pilot_access_distinguishes_legacy_absence_and_unsupported_pointers() -> TestResult {
    let old = export(
        &database(REMOTE, false, &[Some(false)]),
        DcbOrigin::Encrypted,
        None,
    )?;
    let [row] = proof::rows(&old, COMPONENT_ROWS)? else {
        return Err("original legacy turret".into());
    };
    let flag = proof::cell(row, PILOT, "absent")?;
    let (arena, remote) = original_remote(row)?;
    assert_covers(flag, proof::at(remote, "/sourceType")?)?;
    assert_eq!(
        original_child(arena, proof::at(remote, "/fields")?, SIBLING)?["value"],
        true,
        "the old remote object and its original contents still exist",
    );

    let wrong = export(
        &database(UNRELATED, true, &[Some(true)]),
        DcbOrigin::Encrypted,
        None,
    )?;
    let [row] = proof::rows(&wrong, COMPONENT_ROWS)? else {
        return Err("original unsupported turret".into());
    };
    proof::cell(row, PILOT, "unsupported")?;
    let (arena, remote) = original_remote(row)?;
    assert_eq!(
        original_child(arena, proof::at(remote, "/fields")?, PILOT)?["value"],
        true,
        "an unrelated pointer's same-named Bool stays raw",
    );
    Ok(())
}

#[test]
fn turret_pilot_access_normal_keeps_legacy_and_readable_variants() -> TestResult {
    for (target, with_pilot_field, state) in
        [(REMOTE, false, "absent"), (UNRELATED, true, "unsupported")]
    {
        let fixture = database(target, with_pilot_field, &[Some(true)]);
        let (_directory, archive) = common::open(&fixture, DcbOrigin::Plain)?;
        let product = build_catalog(&archive, common::options().with_full_provenance())?;
        let catalog: Value = serde_json::from_slice(product.json())?;
        let [row] = proof::rows(&catalog, COMPONENT_ROWS)? else {
            return Err("original normal-mode turret row".into());
        };
        proof::cell(row, PILOT, state)?;
        let (_, remote) = original_remote(row)?;
        assert_eq!(
            remote.pointer("/sourceType/value").and_then(Value::as_str),
            Some(target),
            "Normal retains the original readable remote subtree",
        );
        if target == UNRELATED {
            let note = proof::rows(&catalog, "/exportHealth/diagnostics")?
                .iter()
                .find(|diagnostic| {
                    diagnostic["stage"] == "projection" && diagnostic["code"] == "unsupportedValue"
                })
                .ok_or("projection diagnostic for the readable remote variant")?;
            assert_eq!(
                note["severity"], "information",
                "a readable retained variant does not prevent normal publication",
            );
            proof::present_text(
                &catalog,
                proof::at(note, "/examples/0")?,
                "field",
                &json!("Components[0].remoteTurret"),
                Some(false),
            )?;
        }
    }
    Ok(())
}

#[test]
fn turret_pilot_access_sdk_keeps_full_and_marker_profiles_consistent() -> TestResult {
    let fixture = database(REMOTE, true, &[Some(true), Some(false)]);
    let (_directory, archive) = common::open(&fixture, DcbOrigin::Encrypted)?;
    let options = CatalogOptions {
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..common::options()
    };
    let catalog: Value =
        serde_json::from_slice(build_catalog(&archive, options.with_full_provenance())?.json())?;
    for mode in [ProvenanceMode::MarkersOnly, ProvenanceMode::Full] {
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?
                .with_provenance_mode(mode);
        session.with_turret_health(
            CatalogRecordSelection::RecordIndex(0),
            None,
            |snapshot| -> TestResult {
                let [enabled, disabled] = snapshot.rows() else {
                    return Err("both physical turret rows".into());
                };
                for (row, expected) in [(enabled, true), (disabled, false)] {
                    let flag = row.allow_vehicle_pilot();
                    assert_eq!(flag.state(), SourceValueState::Present, "present Bool");
                    assert_eq!(flag.value(), Some(&expected), "preserve explicit false");
                    assert_eq!(
                        flag.origin().contains_encrypted_source(),
                        Some(true),
                        "immediate origin"
                    );
                    assert_eq!(
                        flag.origin().source_uses_refs().is_empty(),
                        mode == ProvenanceMode::MarkersOnly,
                        "only Full publishes the original pointer and leaf uses",
                    );
                }
                if mode == ProvenanceMode::Full {
                    let inventory = json!({"provenance": snapshot.source_inventory()});
                    let written = Value::Array(proof::rows(&catalog, COMPONENT_ROWS)?.to_vec());
                    assert_eq!(
                        proof::with_origins(serde_json::to_value(snapshot.rows())?, &inventory)?,
                        proof::with_origins(written, &catalog)?,
                        "the same physical turret rows and original uses reach both outputs",
                    );
                }
                Ok(())
            },
        )??;
    }
    Ok(())
}

fn check_flag(row: &Value, value: bool, encrypted: bool) -> TestResult {
    let flag = proof::present(row, PILOT, &json!(value), Some(encrypted))?;
    let (arena, remote) = original_remote(row)?;
    let fields = proof::at(remote, "/fields")?;
    let raw = original_child(arena, fields, PILOT)?;
    assert_eq!(
        raw["value"], value,
        "the original Bool remains in its raw subtree"
    );
    assert_eq!(
        original_child(arena, fields, SIBLING)?["value"],
        true,
        "the original sibling remains"
    );
    assert_covers(flag, proof::at(remote, "/sourceType")?)?;

    let raw_cell = original_child_cell(arena, fields, PILOT)?;
    assert_covers(flag, raw_cell)
}

fn assert_covers(projected: &Value, original: &Value) -> TestResult {
    let retained = proof::rows(original, "/sourceUsesRefs")?;
    let projected = proof::rows(projected, "/sourceUsesRefs")?;
    assert!(
        !retained.is_empty(),
        "the original value has a physical use"
    );
    assert!(
        retained.iter().all(|usage| projected.contains(usage)),
        "the flattened field retains the same physical Bool or pointer selector",
    );
    Ok(())
}

fn original_remote(row: &Value) -> TestResult<(&Value, &Value)> {
    let arena = proof::at(row, "/additionalFields")?;
    let roots = proof::at(arena, "/roots")?;
    Ok((arena, original_child(arena, roots, "remoteTurret")?))
}

fn original_child<'a>(arena: &'a Value, fields: &Value, name: &str) -> TestResult<&'a Value> {
    proof::at(original_child_cell(arena, fields, name)?, "/value")
}

fn original_child_cell<'a>(arena: &'a Value, fields: &Value, name: &str) -> TestResult<&'a Value> {
    let field = fields
        .as_array()
        .ok_or("ordered raw members")?
        .iter()
        .find(|field| field.pointer("/name/value").and_then(Value::as_str) == Some(name))
        .ok_or("original member")?;
    let index = proof::at(field, "/value/valueIndex")?
        .as_str()
        .ok_or("physical occurrence index")?;
    proof::at(arena, &format!("/values/{index}/value"))
}

fn database(target: &str, with_pilot_field: bool, slots: &[Option<bool>]) -> DataForgeBuilder {
    let mut remote = TestStruct::new(target).field(SIBLING, TestType::Bool);
    if with_pilot_field {
        remote = remote.field(PILOT, TestType::Bool);
    }
    let mut entity = TestEntity::new(OWNER, "FixturePilotAccess", OWNER_PATH);
    for value in slots {
        let pointer = value.map_or(TestValue::Null, |value| {
            let mut body = TestInstance::new(target).value(SIBLING, TestValue::Bool(true));
            if with_pilot_field {
                body = body.value(PILOT, TestValue::Bool(value));
            }
            TestValue::Struct(body)
        });
        entity = entity.component(TestValue::Struct(
            TestInstance::new(TURRET)
                .value("healthModifierRecord", TestValue::Null)
                .value("remoteTurret", pointer),
        ));
    }
    p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .structure(TestStruct::new(MODIFIER))
        .structure(remote)
        .structure(
            TestStruct::new(TURRET)
                .parent(BASE)
                .field(
                    "healthModifierRecord",
                    TestType::ReferenceTo(MODIFIER.to_owned()),
                )
                .field("remoteTurret", TestType::StrongPointer(target.to_owned())),
        )
        .record(entity.record())
}
