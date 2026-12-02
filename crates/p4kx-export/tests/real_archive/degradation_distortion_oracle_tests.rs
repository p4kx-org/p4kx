// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession, ProvenanceMode};
use p4kx_extraction::{Archive, DataForgeEntry, RecordTree, TreeBuilder};
use p4kx_testkit::{ArchiveBuilder, TestEntity, TestEntry, TestInstance, TestValue, test_key};
use serde_json::{Value, json};

use super::fields::Fields;
use super::{Family, TestResult, capture, compare_owner, selection};

#[path = "../it/catalog_durability_lifecycle_fixture.rs"]
mod fixture;

const LIFETIME: &str = "/accumulators/value/0/value/kind/wear/maxLifetimeHours/value/rawBits";
const CURVE: &str = "/accumulators/value/0/value/kind/wear/effectCurve/value/points/value";

#[test]
fn condition_original_oracle_rejects_changed_values_variants_and_physical_slots() -> TestResult {
    with_fixture(|archive| {
        let entry = DataForgeEntry::read(archive)?;
        let forge = entry.open()?;
        let mut trees = TreeBuilder::new();
        let selected = selection::select(&forge, &mut trees)?;
        assert_eq!(
            selected.owners.iter().copied().collect::<Vec<_>>(),
            [0],
            "the fixture selects its original condition owner"
        );
        let original = trees.build(&forge.record(0).ok_or("original fixture owner")?)?;
        let session = CatalogQuerySession::from_entry(
            archive,
            &entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?
        .with_provenance_mode(ProvenanceMode::MarkersOnly);
        let parsed = session.parsed(None)?;
        let degradation = capture(archive, &parsed, 0, Family::Degradation)?;
        let distortion = capture(archive, &parsed, 0, Family::Distortion)?;
        assert_eq!(degradation.len(), 2, "repeated original degradation slots");
        assert_eq!(distortion.len(), 2, "repeated original distortion slots");
        let mut fields = Fields::new(Some(true));
        compare_owner(&original, Family::Degradation, &degradation, &mut fields)?;
        compare_owner(&original, Family::Distortion, &distortion, &mut fields)?;
        assert!(
            fields.accumulators > 0 && fields.curve_points > 0,
            "the fixture exercises authored accumulators and wear curve points"
        );
        payload_mutations(&original, &degradation, &distortion)?;
        array_mutations(&original, &degradation)?;
        slot_mutations(&original, Family::Degradation, &degradation)?;
        slot_mutations(&original, Family::Distortion, &distortion)
    })
}

fn payload_mutations(
    tree: &RecordTree<'_>,
    degradation: &[Value],
    distortion: &[Value],
) -> TestResult {
    reject_mutations(
        tree,
        Family::Degradation,
        degradation,
        [
            (LIFETIME, json!("00000000")),
            ("/stopDegradingIfDestroyed/value", json!(true)),
            (
                "/stopDegradingIfDestroyed/containsEncryptedSource",
                Value::Null,
            ),
            (
                "/accumulators/value/0/value/common/accumulateWhenUnstreamed/state",
                json!("null"),
            ),
            ("/accumulators/value/0/value/kind/type", json!("wetness")),
        ],
    )?;
    reject_mutations(
        tree,
        Family::Distortion,
        distortion,
        [
            ("/maximum/value/rawBits", json!("00000000")),
            ("/powerChangeOnlyAtMaxDistortion/value", json!(true)),
            (
                "/ownerGuid/value",
                json!("00000000-0000-0000-0000-000000000001"),
            ),
        ],
    )?;
    let mut changed = distortion.to_vec();
    *changed
        .get_mut(1)
        .and_then(|row| row.pointer_mut("/decayDelay/value/finite"))
        .ok_or("negative-zero fixture field")? = json!(0.0);
    assert!(
        check(tree, Family::Distortion, &changed).is_err(),
        "negative zero retains its sign"
    );
    Ok(())
}

fn reject_mutations(
    tree: &RecordTree<'_>,
    family: Family,
    rows: &[Value],
    mutations: impl IntoIterator<Item = (&'static str, Value)>,
) -> TestResult {
    for (path, value) in mutations {
        let mut changed = rows.to_vec();
        *changed
            .first_mut()
            .and_then(|row| row.pointer_mut(path))
            .ok_or("original mutation path")? = value;
        assert!(
            check(tree, family, &changed).is_err(),
            "original condition mutation at {path}"
        );
    }
    Ok(())
}

fn array_mutations(tree: &RecordTree<'_>, rows: &[Value]) -> TestResult {
    for path in [CURVE, "/accumulators/value"] {
        let mut changed = rows.to_vec();
        let slots = changed
            .first_mut()
            .and_then(|row| row.pointer_mut(path))
            .and_then(Value::as_array_mut)
            .ok_or("the ordered condition slots")?;
        let [first, second, ..] = slots.as_mut_slice() else {
            return Err("the fixture must supply two ordered condition slots".into());
        };
        std::mem::swap(first, second);
        assert!(
            check(tree, Family::Degradation, &changed).is_err(),
            "original condition order at {path}"
        );
    }
    let mut changed = rows.to_vec();
    changed
        .first_mut()
        .and_then(|row| row.pointer_mut("/accumulators/value"))
        .and_then(Value::as_array_mut)
        .ok_or("original accumulator list")?
        .pop()
        .ok_or("the fixture has an accumulator slot to remove")?;
    assert!(
        check(tree, Family::Degradation, &changed).is_err(),
        "every accumulator slot is required"
    );
    Ok(())
}

fn slot_mutations(tree: &RecordTree<'_>, family: Family, rows: &[Value]) -> TestResult {
    let [first, second, ..] = rows else {
        return Err("the fixture must supply two original components".into());
    };
    let second_ordinal = second
        .get("componentOrdinal")
        .ok_or("the second original component ordinal")?;
    let mut changed = rows.to_vec();
    *changed
        .first_mut()
        .and_then(|row| row.get_mut("componentOrdinal"))
        .ok_or("the first original component ordinal")? = second_ordinal.clone();
    assert!(
        check(tree, family, &changed).is_err(),
        "one owner's component positions remain distinct"
    );
    assert!(
        check(tree, family, std::slice::from_ref(first)).is_err(),
        "every original component is required"
    );
    let mut repeated = rows.to_vec();
    repeated.push(second.clone());
    assert!(
        check(tree, family, &repeated).is_err(),
        "a repeated component is rejected"
    );
    Ok(())
}

fn check(tree: &RecordTree<'_>, family: Family, rows: &[Value]) -> TestResult {
    compare_owner(tree, family, rows, &mut Fields::new(Some(true)))
}

fn with_fixture(check: impl FnOnce(&Archive) -> TestResult) -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    let item = TestEntity::new(
        0x7D51,
        "FixtureConditionOracle",
        "libs/foundry/records/entities/scitem/ships/fixture_condition_oracle.xml",
    )
    .attach_type("Misc")
    .component(fixture::health())
    .component(fixture::degradation(false))
    .component(fixture::distortion())
    .component(fixture::degradation(false))
    .component(TestValue::Struct(
        TestInstance::new("SDistortionParams")
            .value("DecayDelay", TestValue::Single(-0.0))
            .value("Maximum", TestValue::Single(f32::from_bits(0x7fc0_1234)))
            .value("PowerChangeOnlyAtMaxDistortion", TestValue::Bool(true)),
    ))
    .record();
    ArchiveBuilder::new()
        .entry(
            TestEntry::stored("Data/Game2.dcb", fixture::database().record(item).build())
                .encrypted(),
        )
        .write_to(&path)?;
    check(&Archive::open_with_key(path, Some(test_key()))?)
}
