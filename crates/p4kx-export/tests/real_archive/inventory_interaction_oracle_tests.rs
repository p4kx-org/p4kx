// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ProvenanceMode,
};
use p4kx_extraction::{Archive, DataForgeEntry, Record, RecordTree, TreeBuilder};
use p4kx_testkit::{ArchiveBuilder, TestEntry, test_key};
use serde_json::{Value, json};

use super::comparison::{Comparison, Counts};
use super::fields::Fields;
use super::{TestResult, compare_owner, nomination, wire_row};

#[path = "../it/catalog_inventory_interactions_fixture.rs"]
mod fixture;

const CONDITIONS: &str = "/interactable/value/sharedInteractions/value/0/value/conditionList/value/conditionParams/value";
const ACTION: &str = "/interactable/value/interactionTasks/value/0/value/additionalFields/values/0/value/value/value";
const MODIFIER: &str = "/stateTypes/value/0/value/stateModifiers/value/1/value/additionalFields/values/0/value/value/value";
const CARGO_TARGET: &str = "/stateTypes/value/0/value/stateModifiers/value/0/value/cargoVacant/value/target/location/value";
const ALT_TARGET: &str = "/stateTypes/value/0/value/states/value/2/value/stateAutoChange/value/nextState/value/target/location/value";

#[test]
fn interaction_original_oracle_rejects_changed_payloads_targets_and_owner_slots() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", fixture::database().build()).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(test_key()))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let mut trees = TreeBuilder::new();
    let owners = nomination::select(&forge, &mut trees)?;
    assert_eq!(owners, [0], "one physical source provides every witness");
    let record = forge.record(0).ok_or("interaction fixture Record")?;
    let original = trees.build(&record)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?
    .with_provenance_mode(ProvenanceMode::MarkersOnly);
    let output =
        session.with_interactions(CatalogRecordSelection::RecordIndex(0), None, |snapshot| {
            snapshot
                .rows()
                .iter()
                .map(wire_row)
                .collect::<TestResult<Vec<_>>>()
        })??;
    let [interactable, machine] = output.as_slice() else {
        return Err("fixture must emit two original interaction slots".into());
    };
    let counts = check(&record, &original, &output)?;
    assert!(
        [
            counts.condition_members,
            counts.action_members,
            counts.modifier_payloads,
            counts.instances
        ]
        .into_iter()
        .all(|count| count > 0),
        "each mutation has a checked original payload or weak target"
    );

    check_predicate_mutations(&record, &original, interactable, machine)?;

    check_payload_mutations(&record, &original, &output)?;
    check_slot_mutations(&record, &original, interactable, machine)?;
    Ok(())
}

fn check_payload_mutations(
    record: &Record<'_>,
    original: &RecordTree<'_>,
    output: &[Value],
) -> TestResult {
    for (row, path, value) in [
        (0, ACTION, json!(-5)),
        (1, MODIFIER, json!(42)),
        (0, "/sourceType/containsEncryptedSource", Value::Null),
        (
            0,
            "/ownerGuid/value",
            json!("00000000-0000-0000-0000-000000000001"),
        ),
    ] {
        let mut changed = output.to_vec();
        replace(
            changed.get_mut(row).ok_or("mutation fixture row")?,
            path,
            value,
        )?;
        assert!(
            check(record, original, &changed).is_err(),
            "a changed authored payload, marker or owner must fail at {path}"
        );
    }
    Ok(())
}

fn check_slot_mutations(
    record: &Record<'_>,
    original: &RecordTree<'_>,
    interactable: &Value,
    machine: &Value,
) -> TestResult {
    let alternate = machine
        .pointer(ALT_TARGET)
        .ok_or("alternate original instance")?;
    assert_ne!(
        machine.pointer(CARGO_TARGET),
        Some(alternate),
        "two owned states provide distinct physical paths within one Record"
    );
    let mut retargeted = machine.clone();
    replace(&mut retargeted, CARGO_TARGET, alternate.clone())?;
    assert!(
        check(record, original, &[interactable.clone(), retargeted]).is_err(),
        "a different instance fails while Record GUID, index and type are unchanged"
    );
    assert!(
        check(record, original, std::slice::from_ref(interactable)).is_err(),
        "dropping an original component is detected"
    );
    let repeated = [interactable.clone(), machine.clone(), machine.clone()];
    assert!(
        check(record, original, &repeated).is_err(),
        "repeating an original component is detected"
    );
    Ok(())
}

fn check_predicate_mutations(
    record: &Record<'_>,
    original: &RecordTree<'_>,
    interactable: &Value,
    machine: &Value,
) -> TestResult {
    let mut changed = interactable.clone();
    let condition = changed
        .pointer_mut(CONDITIONS)
        .and_then(Value::as_array_mut)
        .ok_or("two authored fixture predicates")?;
    let [first, _] = condition.as_mut_slice() else {
        return Err("two distinct ordered fixture predicates".into());
    };
    replace(
        first,
        "/value/additionalFields/values/0/value/value/value",
        json!(true),
    )?;
    assert!(
        check(record, original, &[changed, machine.clone()]).is_err(),
        "the predicate type and array length cannot conceal a changed value"
    );
    let mut reordered = interactable.clone();
    reordered
        .pointer_mut(CONDITIONS)
        .and_then(Value::as_array_mut)
        .ok_or("two ordered fixture predicates")?
        .swap(0, 1);
    assert!(
        check(record, original, &[reordered, machine.clone()]).is_err(),
        "distinct predicates cannot exchange physical positions"
    );

    Ok(())
}

fn check(record: &Record<'_>, original: &RecordTree<'_>, rows: &[Value]) -> TestResult<Counts> {
    let mut comparison = Comparison {
        fields: Fields(Some(true)),
        counts: Counts::default(),
    };
    compare_owner(
        record,
        original,
        rows.iter().cloned().map(Ok),
        &mut comparison,
    )?;
    Ok(comparison.counts)
}

fn replace(row: &mut Value, path: &str, value: Value) -> TestResult {
    *row.pointer_mut(path)
        .ok_or_else(|| format!("fixture path {path}"))? = value;
    Ok(())
}
