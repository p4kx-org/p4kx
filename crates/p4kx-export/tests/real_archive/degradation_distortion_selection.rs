// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_export::{Kind, is_kind_leftover};
use p4kx_extraction::{DataForge, Record, StructValue, TreeBuilder, Value as Original};

use super::{COMPONENTS, Family, TestResult};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    Component(Family),
    Accumulator(&'static str),
    EmptyAccumulatorList,
    NullAccumulator,
    WearBlock(&'static str),
}

pub(super) struct Selected {
    pub(super) owners: BTreeSet<u32>,
    pub(super) candidates: usize,
    pub(super) variants: BTreeSet<&'static str>,
}

pub(super) fn select<'source>(
    forge: &'source DataForge<'source>,
    trees: &mut TreeBuilder<'source>,
) -> TestResult<Selected> {
    let probes = [Family::Degradation, Family::Distortion].map(|family| {
        let ordinary = forge
            .pointer_probe(COMPONENTS, family.source_type())
            .ok_or("original condition component declaration with instances")?;
        let strict = forge
            .strict_pointer_probe(COMPONENTS, family.source_type())
            .ok_or("strict original condition component declaration")?;
        Ok::<_, Box<dyn std::error::Error>>((ordinary, strict))
    });
    let [degradation, distortion] = probes;
    let probes = [degradation?, distortion?];
    let mut covered = BTreeSet::new();
    let mut selected = Selected {
        owners: BTreeSet::new(),
        candidates: 0,
        variants: BTreeSet::new(),
    };
    for record in forge.records() {
        if !canonical_scope(&record)? {
            continue;
        }
        let mut candidate = false;
        for (ordinary, strict) in &probes {
            let owns = trees.holds(ordinary, &record)?;
            if trees.holds(strict, &record)? != owns {
                return Err("condition source pointer probes disagree".into());
            }
            candidate |= owns;
        }
        if candidate {
            selected.candidates += 1;
            let tree = trees.build(&record)?;
            let Some(Original::Array(components)) = tree.field(COMPONENTS) else {
                return Err("condition probe without original Components".into());
            };
            let roles = roles(components)?;
            if !roles.is_subset(&covered) {
                selected.owners.insert(record.index());
                covered.extend(roles);
            }
        }
    }
    finish(selected, &covered)
}

fn finish(mut selected: Selected, covered: &BTreeSet<Role>) -> TestResult<Selected> {
    if [Family::Degradation, Family::Distortion]
        .into_iter()
        .any(|family| !covered.contains(&Role::Component(family)))
    {
        return Err(
            "source oracle needs positive original Degradation and Distortion owners".into(),
        );
    }
    for role in covered {
        if let Role::Accumulator(variant) = role {
            selected.variants.insert(*variant);
        }
    }
    if selected.variants.is_empty() {
        return Err("original degradation sources have no populated accumulator variant".into());
    }
    Ok(selected)
}

fn canonical_scope(record: &Record<'_>) -> TestResult<bool> {
    let source_type = record.type_name()?;
    let path = record.record_path()?;
    for kind in [Kind::Items, Kind::Ships, Kind::Commodities] {
        let rule = kind.rule().ok_or("condition owner Record admission")?;
        if rule.type_name == source_type && rule.matches_path(path) {
            return Ok(!is_kind_leftover(kind, path, record.name()?));
        }
    }
    Ok(false)
}

fn roles(components: &[Original<'_>]) -> TestResult<BTreeSet<Role>> {
    let mut roles = BTreeSet::new();
    for raw in components {
        let Original::Struct(component) = raw else {
            continue;
        };
        if component.type_name() == Family::Distortion.source_type() {
            roles.insert(Role::Component(Family::Distortion));
        }
        if component.type_name() != Family::Degradation.source_type() {
            continue;
        }
        roles.insert(Role::Component(Family::Degradation));
        if let Some(Original::Array(accumulators)) = component.field("accumulators") {
            if accumulators.is_empty() {
                roles.insert(Role::EmptyAccumulatorList);
            }
            for original in accumulators {
                accumulator_roles(original, &mut roles)?;
            }
        }
    }
    Ok(roles)
}

fn accumulator_roles(original: &Original<'_>, roles: &mut BTreeSet<Role>) -> TestResult {
    match original {
        Original::Null => {
            roles.insert(Role::NullAccumulator);
        }
        Original::Struct(source) => {
            let original_type = source.type_name();
            let variant = super::mapping::ACCUMULATORS
                .iter()
                .copied()
                .find(|name| *name == original_type)
                .ok_or("unreviewed original degradation accumulator variant")?;
            roles.insert(Role::Accumulator(variant));
            if original_type == "SWearAccumulatorParams" {
                wear_roles(source, roles);
            }
        }
        _ => return Err("unreadable original degradation accumulator slot".into()),
    }
    Ok(())
}

fn wear_roles(source: &StructValue<'_>, roles: &mut BTreeSet<Role>) {
    for field in super::mapping::WEAR_OWNED {
        if matches!(source.field(field), Some(Original::Struct(_))) {
            roles.insert(Role::WearBlock(field));
        }
    }
}
