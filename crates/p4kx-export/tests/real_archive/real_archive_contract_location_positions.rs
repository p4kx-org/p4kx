// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Check physical occurrences independently of the SDK's normalized content pooling.

use std::collections::HashSet;
use std::ptr;

use p4kx_export::Kind;
use p4kx_export::catalog_queries::contract_locations::ContractLocationSnapshot;
use p4kx_extraction::{Guid, RecordTree, StructValue, Value};

use super::TestResult;
use crate::contract_location_query_sdk as physical;

pub(super) fn verify<'t, 's>(
    kind: Kind,
    tree: &'t RecordTree<'s>,
    result: &ContractLocationSnapshot<'_>,
    encrypted: Option<bool>,
) -> TestResult {
    // Two identical property bodies can occupy different physical slots.
    let mut selected = HashSet::new();
    let mut include = |property: &'t StructValue<'s>| {
        if let Some(value) = structure(property, "value") {
            selected.insert(ptr::from_ref(value));
        }
    };
    match kind {
        Kind::Contracts => generator(tree.root(), &mut include),
        Kind::ContractTemplates => context(tree.root(), "contractProperties", &mut include),
        Kind::MissionBrokerEntries => context(tree.root(), "properties", &mut include),
        _ => return Err("expected a physical mission owner".into()),
    }
    let mut originals = physical::original_values(tree);
    originals.retain(|_, value| selected.contains(&ptr::from_ref(*value)));
    check_positions(
        originals.keys().copied(),
        result.occurrences.iter().map(|entry| entry.value_ordinal),
    )?;
    physical::compare(tree, &originals, result, encrypted)
}

fn check_positions(
    expected: impl Iterator<Item = u64>,
    observed: impl Iterator<Item = u64>,
) -> TestResult {
    if !expected.eq(observed) {
        return Err("location occurrences differ from the ordered physical property slots".into());
    }
    Ok(())
}

fn structure<'t, 's>(owner: &'t StructValue<'s>, name: &str) -> Option<&'t StructValue<'s>> {
    as_struct(owner.field(name)?)
}

const fn as_struct<'t, 's>(value: &'t Value<'s>) -> Option<&'t StructValue<'s>> {
    match value {
        Value::Struct(value) => Some(value),
        _ => None,
    }
}

fn array<'t, 's>(
    owner: &'t StructValue<'s>,
    name: &str,
) -> impl Iterator<Item = &'t StructValue<'s>> + use<'t, 's> {
    let values: &[Value<'s>] = match owner.field(name) {
        Some(Value::Array(values)) => values,
        _ => &[],
    };
    values.iter().filter_map(as_struct)
}

fn generator<'t, 's>(root: &'t StructValue<'s>, include: &mut impl FnMut(&'t StructValue<'s>)) {
    let mut overrides = |params: &'t StructValue<'s>| {
        array(params, "propertyOverrides").for_each(&mut *include);
    };
    for handler in array(root, "generators") {
        if let Some(params) = structure(handler, "contractParams") {
            overrides(params);
        }
        for group in [
            "contracts",
            "introContracts",
            "legacyContracts",
            "PVPBountyContract",
        ] {
            for contract in array(handler, group) {
                if let Some(params) = structure(contract, "paramOverrides") {
                    overrides(params);
                }
                for sub in array(contract, "subContracts") {
                    overrides(structure(sub, "paramOverrides").unwrap_or(sub));
                }
            }
        }
    }
}

fn context<'t, 's>(
    root: &'t StructValue<'s>,
    properties: &str,
    include: &mut impl FnMut(&'t StructValue<'s>),
) {
    array(root, properties).for_each(&mut *include);
    if let Some(property) = structure(root, properties)
        && matches!(property.field("missionVariableName"), Some(Value::String(name) | Value::Enum(name)) if !name.is_empty())
    {
        include(property);
    }
    let mut objectives: Vec<_> = array(root, "objectiveTokens").collect();
    while let Some(objective) = objectives.pop() {
        if !matches!(objective.field("id"), Some(Value::Guid(id)) if *id != Guid::default()) {
            continue;
        }
        for wrapper in array(objective, "properties").chain(structure(objective, "properties")) {
            if let Some(property) = structure(wrapper, "property") {
                include(property);
            }
        }
        objectives.extend(array(objective, "childMissionPhases"));
    }
}

#[test]
fn physical_slots_require_exact_multiplicity_order_and_empty_owners() -> TestResult {
    let expected = [4, 11];
    check_positions(expected.into_iter(), expected.into_iter())?;
    for invalid in [&[4][..], &[4, 4], &[11, 4], &[4, 11, 15]] {
        assert!(
            check_positions(expected.into_iter(), invalid.iter().copied()).is_err(),
            "invalid physical sequence {invalid:?}"
        );
    }
    check_positions([].into_iter(), [].into_iter())?;
    assert!(
        check_positions([].into_iter(), [4].into_iter()).is_err(),
        "empty owners cannot gain a property"
    );
    Ok(())
}
