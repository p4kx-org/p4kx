// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

#[cfg(test)]
use std::path::Path;

use p4kx_extraction::{CancelToken, DecimalU64, SourcedValue};
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::component::{Component, ComponentKey};
use super::number::Number;
use super::weapon_regen::Regen;
use crate::CatalogError;
#[cfg(test)]
use crate::ExportAccountingError;
use crate::catalog_queries::equipment::{FireRateUnit, WeaponActions};
#[cfg(test)]
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use crate::catalog_query_session::checkpoint;
use crate::catalog_rows::staged::StagedCatalogRows;
#[cfg(test)]
use crate::catalog_rows::staged::StagedCatalogTable;
use crate::catalog_v3::catalog_weapon_actions::{
    ConditionalAction, SequenceActionEntry, WeaponActionKind,
};
#[cfg(test)]
use crate::item_stats::WEAPON_COMPONENT;
use crate::resource_float::ResourceFloat32;

#[path = "weapon_beams.rs"]
mod beams;

use beams::{Beam, Tractor};

#[cfg(test)]
#[path = "weapon_beam_witness.rs"]
mod beam_witness;

#[cfg(test)]
#[path = "weapon_actions_tests.rs"]
mod tests;

pub(super) const PATH: &str = "configurations.weaponActions";

/// Stages the selected weapon fields using the per-owner canonical visitor.
#[cfg(test)]
pub(super) fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
) -> Result<StagedCatalogTable, ReducedError> {
    let mut staged = StagedCatalogRows::new(scratch, cancel);
    let mut observed = 0_usize;
    let summary = parsed.visit_weapon_sources(
        CatalogRecordSelection::All,
        cancel,
        |index, snapshot| -> Result<(), ReducedError> {
            for owner in snapshot.rows() {
                for source in &owner.weapon_actions {
                    append(&mut staged, index, source, cancel)?;
                }
                observed = observed
                    .checked_add(owner.weapon_actions.len())
                    .ok_or_else(|| CatalogError::from(ExportAccountingError::CounterOverflow))?;
            }
            Ok(())
        },
    )?;
    let table = parsed.project_fallible(cancel, |_, _, forge| {
        Ok::<_, ReducedError>(
            staged.finish_matching_source_types(forge, |name| name == WEAPON_COMPONENT)?,
        )
    })?;
    completeness::inventory(PATH, table.availability(), summary.coverage())?;
    completeness::rows(PATH, observed, table.len())?;
    Ok(table)
}

/// Stages one physical weapon without reading its Item again.
pub(super) fn append(
    staged: &mut StagedCatalogRows<'_>,
    owner_index: u32,
    source: &WeaponActions<'_>,
    cancel: Option<&CancelToken>,
) -> Result<(), ReducedError> {
    if ComponentKey::read(source.owner(), PATH)?.record != owner_index {
        return Err(incomplete());
    }
    let originals = source.action_nodes();
    let mut action_nodes = Vec::new();
    action_nodes
        .try_reserve_exact(originals.len())
        .map_err(CatalogError::SourceUseAllocation)?;
    for action in originals {
        checkpoint(cancel)?;
        let position = completeness::cell(PATH, action.source_ordinal())?;
        if position.value.is_none() {
            return Err(incomplete());
        }
        action_nodes.push(Action {
            source_type: text(action.source_type())?,
            source_value_ordinal: position,
            kind: Kind::read(action.kind(), source)?,
        });
    }
    staged.append(&Row {
        owner: source.owner().into(),
        weapon_regen_consumer_params: completeness::cell(
            PATH,
            source.weapon_regen_consumer_params(),
        )?
        .try_map(|value| Regen::read(value))?,
        fire_actions: links(source, source.fire_actions())?,
        aim_action: link(source, source.aim_action())?,
        action_nodes,
    })?;
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Row<'read> {
    #[serde(flatten)]
    owner: Component<'read>,
    weapon_regen_consumer_params: Cell<Regen>,
    fire_actions: Cell<Vec<Cell<u32>>>,
    aim_action: Cell<u32>,
    action_nodes: Vec<Action<'read>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Action<'read> {
    source_type: Cell<&'read str>,
    source_value_ordinal: Cell<&'read DecimalU64>,
    kind: Kind<'read>,
}

#[derive(Serialize)]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Kind<'read> {
    Single(FiringInputs<'read>),
    Rapid {
        #[serde(flatten)]
        rate: FiringInputs<'read>,
        fire_during_spin_up: Cell<&'read bool>,
        spin_up_time: Quantity,
        spin_down_time: Quantity,
    },
    Burst(FiringInputs<'read>),
    Beam(Box<Beam<'read>>),
    TractorBeam(Box<Tractor>),
    Mining {
        scanning_always_active: Cell<&'read bool>,
    },
    GatheringBeam {
        collection_rate: Quantity,
        energy_draw: Quantity,
    },
    HealingBeam {
        hit_type: Cell<&'read str>,
        healing_mode: Cell<&'read str>,
        #[serde(rename = "mSCUPerSec")]
        m_scu_per_sec: Quantity,
        battery_drain_per_sec: Quantity,
    },
    SalvageRepair {
        hit_type: Cell<&'read str>,
        salvage_repair_mode: Cell<&'read str>,
        max_health_repair_rate: Quantity,
        max_damage_map_repair_rate: Quantity,
        material_efficiency: Quantity,
    },
    Aim,
    Sequence {
        mode: Cell<&'read str>,
        sequence_entries: Cell<Vec<Cell<SequenceEntry<'read>>>>,
    },
    Parallel {
        weapon_actions: Cell<Vec<Cell<u32>>>,
    },
    Conditional(Condition),
    DynamicConditional(Condition),
    Toggle(Child),
    Charged(Child),
    Authored,
}

impl<'read> Kind<'read> {
    fn read(
        kind: &'read WeaponActionKind<'_>,
        weapon: &WeaponActions<'_>,
    ) -> Result<Self, ReducedError> {
        Ok(match kind {
            WeaponActionKind::Single(_) => Self::Single(FiringInputs::read(kind)?),
            WeaponActionKind::Rapid(action) => Self::Rapid {
                rate: FiringInputs::read(kind)?,
                fire_during_spin_up: completeness::cell(PATH, &action.fire_during_spin_up)?,
                spin_up_time: quantity(&action.spin_up_time)?,
                spin_down_time: quantity(&action.spin_down_time)?,
            },
            WeaponActionKind::Burst(_) => Self::Burst(FiringInputs::read(kind)?),
            WeaponActionKind::Beam(beam) => Self::Beam(Box::new(Beam::read(beam)?)),
            WeaponActionKind::TractorBeam(beam) => {
                Self::TractorBeam(Box::new(Tractor::read(beam)?))
            }
            WeaponActionKind::Aim(_) => Self::Aim,
            WeaponActionKind::Mining(action) => Self::Mining {
                scanning_always_active: completeness::cell(PATH, &action.scanning_always_active)?,
            },
            WeaponActionKind::GatheringBeam(action) => Self::GatheringBeam {
                collection_rate: quantity(&action.collection_rate)?,
                energy_draw: quantity(&action.energy_draw)?,
            },
            WeaponActionKind::HealingBeam(action) => Self::HealingBeam {
                hit_type: text(&action.hit_type)?,
                healing_mode: text(&action.healing_mode)?,
                m_scu_per_sec: quantity(&action.m_scu_per_sec)?,
                battery_drain_per_sec: quantity(&action.battery_drain_per_sec)?,
            },
            WeaponActionKind::SalvageRepair(action) => Self::SalvageRepair {
                hit_type: text(&action.hit_type)?,
                salvage_repair_mode: text(&action.salvage_repair_mode)?,
                max_health_repair_rate: quantity(&action.max_health_repair_rate)?,
                max_damage_map_repair_rate: quantity(&action.max_damage_map_repair_rate)?,
                material_efficiency: quantity(&action.material_efficiency)?,
            },
            WeaponActionKind::Sequence(sequence) => Self::Sequence {
                mode: text(sequence.mode())?,
                sequence_entries: completeness::list(PATH, sequence.sequence_entries(), |entry| {
                    SequenceEntry::read(weapon, entry)
                })?,
            },
            WeaponActionKind::Parallel(parallel) => Self::Parallel {
                weapon_actions: links(weapon, parallel.weapon_actions())?,
            },
            WeaponActionKind::Conditional(condition) => {
                Self::Conditional(Condition::read(weapon, condition)?)
            }
            WeaponActionKind::DynamicConditional(condition) => {
                Self::DynamicConditional(Condition::read(weapon, condition)?)
            }
            WeaponActionKind::Toggle(toggle) => {
                Self::Toggle(Child::read(weapon, toggle.weapon_action())?)
            }
            WeaponActionKind::Charged(charge) => {
                Self::Charged(Child::read(weapon, charge.weapon_action())?)
            }
            WeaponActionKind::Authored(_) => Self::Authored,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FiringInputs<'read> {
    fire_rate: Cell<&'read i32>,
    fire_rate_unit: FireRateUnit,
    heat_per_shot: Quantity,
}

impl<'read> FiringInputs<'read> {
    fn read(action: &'read WeaponActionKind<'_>) -> Result<Self, ReducedError> {
        Ok(Self {
            fire_rate: completeness::cell(PATH, action.fire_rate().ok_or_else(incomplete)?)?,
            fire_rate_unit: FireRateUnit::DischargesPerMinute,
            heat_per_shot: quantity(&action.shot().ok_or_else(incomplete)?.heat_per_shot)?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SequenceEntry<'read> {
    #[serde(flatten)]
    child: Child,
    delay: Quantity,
    unit: Cell<&'read str>,
    repetitions: Cell<&'read i32>,
}

impl<'read> SequenceEntry<'read> {
    fn read(
        weapon: &WeaponActions<'_>,
        entry: &'read SequenceActionEntry<'_>,
    ) -> Result<Self, ReducedError> {
        Ok(Self {
            child: Child::read(weapon, entry.weapon_action())?,
            delay: quantity(entry.delay())?,
            unit: text(entry.unit())?,
            repetitions: completeness::cell(PATH, entry.repetitions())?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Child {
    weapon_action: Cell<u32>,
    action_source_value_ordinal: Option<Cell<DecimalU64>>,
}

impl Child {
    pub(super) fn read(
        weapon: &WeaponActions<'_>,
        slot: &SourcedValue<u32>,
    ) -> Result<Self, ReducedError> {
        let weapon_action = completeness::cell(PATH, slot)?.map(|index| *index);
        let action_source_value_ordinal = weapon_action
            .value
            .map(|index| {
                let action = weapon.mode(index).ok_or_else(incomplete)?;
                completeness::cell(PATH, action.source_ordinal())
                    .map(|cell| cell.map(|value| *value))
            })
            .transpose()?;
        Ok(Self {
            weapon_action,
            action_source_value_ordinal,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Condition {
    conditional_weapon_actions: Cell<Vec<Cell<Child>>>,
    default_weapon_action: Cell<u32>,
    default_action_source_value_ordinal: Option<Cell<DecimalU64>>,
}

impl Condition {
    pub(super) fn read(
        weapon: &WeaponActions<'_>,
        condition: &ConditionalAction<'_>,
    ) -> Result<Self, ReducedError> {
        let default = Child::read(weapon, condition.default_weapon_action())?;
        Ok(Self {
            conditional_weapon_actions: completeness::list(
                PATH,
                condition.conditional_weapon_actions(),
                |entry| Child::read(weapon, entry.weapon_action()),
            )?,
            default_weapon_action: default.weapon_action,
            default_action_source_value_ordinal: default.action_source_value_ordinal,
        })
    }
}
type Quantity = Cell<Number<'static>>;

fn text<'read>(value: &'read SourcedValue<&str>) -> Result<Cell<&'read str>, ReducedError> {
    Ok(completeness::cell(PATH, value)?.map(|value| *value))
}

fn quantity(value: &SourcedValue<ResourceFloat32>) -> Result<Quantity, ReducedError> {
    Ok(completeness::cell(PATH, value)?.map(Number::from))
}

fn link(weapon: &WeaponActions<'_>, slot: &SourcedValue<u32>) -> Result<Cell<u32>, ReducedError> {
    completeness::cell(PATH, slot)?.try_map(|target| verify(weapon, *target))
}

fn links(
    weapon: &WeaponActions<'_>,
    slots: &SourcedValue<Vec<SourcedValue<u32>>>,
) -> Result<Cell<Vec<Cell<u32>>>, ReducedError> {
    completeness::list(PATH, slots, |target| verify(weapon, *target))
}

fn verify(weapon: &WeaponActions<'_>, target: u32) -> Result<u32, ReducedError> {
    weapon.mode(target).map(|_| target).ok_or_else(incomplete)
}

const fn incomplete() -> ReducedError {
    ReducedError::IncompleteScope(PATH)
}
