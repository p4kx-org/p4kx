// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_extraction::{Archive, OpenOptions, SourceValueState};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue, test_key,
};
use serde_json::{Value, json};

use super::ElectricalBehavior;
use crate::catalog_queries::weather::{LightningTargetMode, LightningTargetPayload};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use crate::{BuiltCatalog, CatalogOptions, build_catalog};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const OWNER: &str = "ElectricalBehavior";
const LIGHTNING: &str = "LightningBehavior";
const EFFECT: &str = "LightningBehavior_Effect";
const TARGET: &str = "LightningTargetMode";
const INTERNAL: &str = "LightningTargetMode_InternalPlanet";
const OTHER: &str = "FixtureExternalMode";
const RANGE: &str = "Range";

#[test]
fn electrical_behaviors_share_catalog_and_selected_sdk_projection() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", fixture()).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with(&path, OpenOptions::new().key(Some(test_key())))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let projected = session.with_electrical_behaviors(
        CatalogRecordSelection::RecordIndex(0),
        None,
        |snapshot| {
            let [owner] = snapshot.rows() else {
                return Err("expected the selected physical Record".into());
            };
            assert!(
                snapshot.coverage().incomplete_fields.is_empty(),
                "null slots and unfamiliar declared types are fully represented"
            );
            assert_eq!(snapshot.source_inventory().source_count(), 0);
            assert_eq!(snapshot.source_inventory().use_count(), 0);
            verify_owner(owner)?;
            Ok::<_, Box<dyn std::error::Error>>(serde_json::to_value(snapshot.rows())?)
        },
    )??;
    let catalog = build_catalog(
        &archive,
        CatalogOptions::new(UNIX_EPOCH).with_full_provenance(),
    )?;
    verify_catalog_row(&catalog, &projected)
}

fn verify_catalog_row(catalog: &BuiltCatalog, projected: &Value) -> TestResult {
    let mut json: Value = serde_json::from_slice(catalog.json())?;
    let rows = json
        .pointer_mut("/configurations/electricalBehaviors/rows")
        .and_then(Value::as_array_mut)
        .ok_or("electrical behaviour table")?;
    let [row] = rows.as_mut_slice() else {
        return Err("only owners are selected by the table".into());
    };
    let field = "/lightning/value/effects/value/0/value/targetModes/value/0/value/payload";
    assert_eq!(
        row.pointer(&format!("{field}/value/kind")),
        Some(&json!("internalPlanet")),
        "v3 carries the original type as a stable classification"
    );
    let uses = row
        .pointer(&format!("{field}/sourceUsesRefs"))
        .and_then(Value::as_array)
        .ok_or("the Full Catalog lightning reference list")?;
    assert!(
        !uses.is_empty()
            && uses.iter().all(|id| catalog
                .summary()
                .source_inventory()
                .iter_uses()
                .any(|used| id.as_str() == Some(used.id().as_str()))),
        "the classified source has complete references in the Full Catalog inventory"
    );
    crate::marker_projection::project_full_value(row)?;
    let selected = projected.as_array().ok_or("the selected SDK rows")?;
    assert_eq!(
        rows.as_slice(),
        selected.as_slice(),
        "SDK and Full Catalog agree on values, states and markers"
    );
    Ok(())
}

fn verify_owner(owner: &ElectricalBehavior<'_>) -> TestResult {
    assert_eq!(
        owner.source().record_index().value(),
        Some(&0),
        "the enclosing source is the physical Record"
    );
    let lightning = owner
        .lightning()
        .value()
        .ok_or("original lightning Class")?;
    let [effect] = lightning
        .effects()
        .value()
        .ok_or("original effect array")?
        .as_slice()
    else {
        return Err("one original effect is expected".into());
    };
    let effect = effect.value().ok_or("original effect slot")?;
    let [internal, null, other] = effect
        .target_modes()
        .value()
        .ok_or("original target-mode array")?
        .as_slice()
    else {
        return Err("three original target slots are expected".into());
    };
    let internal = internal.value().ok_or("original internal target slot")?;
    verify_internal(internal)?;
    assert_eq!(
        null.state(),
        SourceValueState::Null,
        "a null pointer keeps its physical slot"
    );
    let other = other.value().ok_or("original unfamiliar target slot")?;
    assert!(
        matches!(other.payload().value(), Some(LightningTargetPayload::Other)),
        "an unfamiliar derived type remains present"
    );
    assert_eq!(
        other.source_type().value(),
        Some(&OTHER),
        "the exact unfamiliar type is available"
    );
    let [field] = other.additional_fields().roots() else {
        return Err("the unfamiliar target retains its original field".into());
    };
    assert_eq!(
        field.name().value(),
        Some(&"fixtureThreshold"),
        "uninterpreted fields remain addressable"
    );
    Ok(())
}

fn verify_internal(internal: &LightningTargetMode<'_>) -> TestResult {
    let Some(LightningTargetPayload::InternalPlanet(parameters)) = internal.payload().value()
    else {
        return Err("the first pointer selects the concrete internal target mode".into());
    };
    assert_eq!(
        internal.enable().value(),
        Some(&true),
        "the parent declares the inherited flag"
    );
    assert_eq!(
        internal.payload().origin().contains_encrypted_source(),
        Some(true),
        "the classification is derived from the encrypted source type"
    );
    assert_eq!(
        parameters
            .intensity
            .value()
            .map(crate::resource_float::ResourceFloat32::raw_bits),
        Some(0x8000_0000),
        "signed zero remains the exact authored Single"
    );
    let distance = parameters
        .distance_range
        .value()
        .ok_or("authored distance range")?;
    assert_eq!(
        (
            distance
                .minimum()
                .value()
                .and_then(crate::resource_float::ResourceFloat32::finite),
            distance
                .maximum()
                .value()
                .and_then(crate::resource_float::ResourceFloat32::finite),
        ),
        (Some(12.0), Some(6.0)),
        "distance endpoints retain source order without normalisation"
    );
    assert_eq!(
        distance.minimum().origin().contains_encrypted_source(),
        Some(true),
        "each range endpoint has an independent original provenance marker"
    );
    Ok(())
}

fn fixture() -> Vec<u8> {
    let effects = TestValue::Array(vec![TestValue::Struct(
        TestInstance::new(EFFECT).value("targetModes", target_modes()),
    )]);
    DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new(OWNER).field("lightning", TestType::Class(LIGHTNING.to_owned())))
        .structure(TestStruct::new(LIGHTNING).array("effects", TestType::Class(EFFECT.to_owned())))
        .structure(
            TestStruct::new(EFFECT)
                .array("targetModes", TestType::StrongPointer(TARGET.to_owned())),
        )
        .structure(TestStruct::new(TARGET).field("enable", TestType::Bool))
        .structure(
            TestStruct::new(INTERNAL)
                .parent(TARGET)
                .field("minimumInterval", TestType::Single)
                .field("referenceInterval", TestType::Single)
                .field("length", TestType::Class(RANGE.to_owned()))
                .field("scaleMultiplier", TestType::Single)
                .field("intensity", TestType::Single)
                .field("distanceRange", TestType::Class(RANGE.to_owned())),
        )
        .structure(
            TestStruct::new(RANGE)
                .field("minimum", TestType::Single)
                .field("maximum", TestType::Single),
        )
        .structure(
            TestStruct::new(OTHER)
                .parent(TARGET)
                .field("fixtureThreshold", TestType::UInt32),
        )
        .record(
            TestRecord::new(
                1,
                OWNER,
                "ElectricalBehavior.Fixture",
                "fixture/weather.xml",
            )
            .value(
                "lightning",
                TestValue::Struct(TestInstance::new(LIGHTNING).value("effects", effects)),
            ),
        )
        .build()
}

fn target_modes() -> TestValue {
    TestValue::Array(vec![
        TestValue::Struct(
            TestInstance::new(INTERNAL)
                .value("enable", TestValue::Bool(true))
                .value("minimumInterval", TestValue::Single(2.0))
                .value("referenceInterval", TestValue::Single(4.0))
                .value("length", range(1.0, 2.0))
                .value("scaleMultiplier", TestValue::Single(3.0))
                .value("intensity", TestValue::Single(-0.0))
                .value("distanceRange", range(12.0, 6.0)),
        ),
        TestValue::Null,
        TestValue::Struct(
            TestInstance::new(OTHER).value("fixtureThreshold", TestValue::UInt32(21)),
        ),
    ])
}

fn range(minimum: f32, maximum: f32) -> TestValue {
    TestValue::Struct(
        TestInstance::new(RANGE)
            .value("minimum", TestValue::Single(minimum))
            .value("maximum", TestValue::Single(maximum)),
    )
}
