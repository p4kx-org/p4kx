// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_export::{Kind, is_kind_leftover};
use p4kx_extraction::{DataForge, Record, StructValue, TreeBuilder, Value as Original};

use super::comparison::modifier_properties;
use super::{COMPONENTS, INTERACTABLE, MACHINE, TestResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    Interactable,
    Machine,
    Condition,
    Action,
    Modifier,
    Instance,
}

const REQUIRED: [Role; 6] = [
    Role::Interactable,
    Role::Machine,
    Role::Condition,
    Role::Action,
    Role::Modifier,
    Role::Instance,
];

pub(super) fn select<'source>(
    forge: &'source DataForge<'source>,
    trees: &mut TreeBuilder<'source>,
) -> TestResult<Vec<u32>> {
    let mut covered = BTreeSet::new();
    let mut selected = Vec::new();
    let mut examined = 0;
    for record in forge.records() {
        let Some(kind) = source_kind(&record)? else {
            continue;
        };
        let tree = trees.build(&record)?;
        let Some(Original::Array(original)) = tree.field(COMPONENTS) else {
            continue;
        };
        if kind == Kind::Crafters
            && !structs(original).any(|component| component.type_name() == "CrafterComponentParams")
        {
            continue;
        }
        examined += 1;
        let roles = record_roles(original);
        if !roles.is_subset(&covered) {
            covered.extend(roles);
            selected.push(record.index());
            if REQUIRED.into_iter().all(|role| covered.contains(&role)) {
                return Ok(selected);
            }
        }
    }
    let missing: Vec<_> = REQUIRED
        .into_iter()
        .filter(|role| !covered.contains(role))
        .collect();
    Err(format!(
        "installed Build lacks original interaction witnesses for {missing:?} after examining {examined} physical component arrays"
    )
    .into())
}

fn source_kind(record: &Record<'_>) -> TestResult<Option<Kind>> {
    let source_type = record.type_name()?;
    let path = record.record_path()?;
    for kind in [
        Kind::Items,
        Kind::Ships,
        Kind::Commodities,
        Kind::MineableEntities,
        Kind::Crafters,
    ] {
        let rule = kind.rule().ok_or("interaction owner Record rule")?;
        if rule.type_name == source_type && rule.matches_path(path) {
            return Ok((!is_kind_leftover(kind, path, record.name()?)).then_some(kind));
        }
    }
    Ok(None)
}

fn record_roles(original: &[Original<'_>]) -> BTreeSet<Role> {
    let mut roles = BTreeSet::new();
    for component in structs(original) {
        if matches!(component.type_name(), INTERACTABLE | MACHINE) {
            roles.extend(evidence(component));
        }
    }
    roles
}

fn evidence(component: &StructValue<'_>) -> BTreeSet<Role> {
    let mut roles = BTreeSet::new();
    if let Some(Original::Struct(data)) = component.field("Interactable") {
        roles.insert(Role::Interactable);
        for shared in units(data, "SharedInteractions") {
            if let Some(Original::Struct(conditions)) = shared.field("conditionList")
                && ["conditionParams", "conditionToHideParams"]
                    .into_iter()
                    .any(|name| units(conditions, name).any(|unit| has_extra(unit, &[])))
            {
                roles.insert(Role::Condition);
            }
        }
        if ["interactionTasks", "actionHandlerTasks", "itemActionTasks"]
            .into_iter()
            .any(|array| units(data, array).next().is_some())
        {
            roles.insert(Role::Action);
        }
        for point in units(data, "InteractionPoints") {
            if units(point, "InteractionPointModifiers").any(|modifier| has_extra(modifier, &[])) {
                roles.insert(Role::Modifier);
            }
            if units(point, "Interactions").any(|link| instance(link, "Interaction")) {
                roles.insert(Role::Instance);
            }
        }
    }
    if component.type_name() == MACHINE {
        for category in units(component, "StateTypes") {
            roles.insert(Role::Machine);
            if instance(category, "DefaultState") || units(category, "States").any(state_instances)
            {
                roles.insert(Role::Instance);
            }
            for modifier in units(category, "StateModifiers") {
                let (_, links) = modifier_properties(modifier.type_name());
                let typed: Vec<_> = links.iter().map(|(name, _)| *name).collect();
                if typed.iter().any(|name| instance(modifier, name)) {
                    roles.extend([Role::Instance, Role::Modifier]);
                } else if has_extra(modifier, &typed) {
                    roles.insert(Role::Modifier);
                }
            }
        }
    }
    roles
}

fn state_instances(state: &StructValue<'_>) -> bool {
    units(state, "Interactions")
        .any(|transition| instance(transition, "Interaction") || instance(transition, "NextState"))
        || matches!(
            state.field("StateAutoChange"),
            Some(Original::Struct(change)) if instance(change, "NextState")
        )
        || matches!(
            state.field("interactionPoints"),
            Some(Original::Array(points)) if points.iter().any(is_instance_reference)
        )
}

fn is_instance_reference(value: &Original<'_>) -> bool {
    matches!(value, Original::Reference(target) if target.location().is_some())
}

fn has_extra(unit: &StructValue<'_>, typed: &[&str]) -> bool {
    unit.fields()
        .iter()
        .any(|field| !typed.contains(&field.name()) && has_payload(field.value()))
}

fn has_payload(value: &Original<'_>) -> bool {
    match value {
        Original::Array(values) => values.iter().any(has_payload),
        Original::Struct(unit) => has_extra(unit, &[]),
        Original::Reference(_) => true,
        value => value.is_scalar(),
    }
}

fn instance(unit: &StructValue<'_>, field: &str) -> bool {
    unit.field(field).is_some_and(is_instance_reference)
}

fn units<'read, 'source>(
    owner: &'read StructValue<'source>,
    name: &str,
) -> impl Iterator<Item = &'read StructValue<'source>> {
    let elements = match owner.field(name) {
        Some(Original::Array(elements)) => elements.as_ref(),
        _ => &[],
    };
    structs(elements)
}

fn structs<'read, 'source>(
    elements: &'read [Original<'source>],
) -> impl Iterator<Item = &'read StructValue<'source>> {
    elements.iter().filter_map(|element| match element {
        Original::Struct(unit) => Some(unit),
        _ => None,
    })
}
