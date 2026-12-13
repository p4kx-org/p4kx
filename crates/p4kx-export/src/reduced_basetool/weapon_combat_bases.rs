// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;

use p4kx_extraction::{CancelToken, DecimalU64, SourceValueState, SourcedValue};
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::component::{Component, ComponentKey};
use super::number::{Float, Number};
use super::record_targets::RecordTargets;
use super::weapon_actions::{Child, Condition};
use crate::CatalogError;
use crate::catalog_queries::equipment::{
    CombatModel, CombatUnits, CombinedWeaponOwner, DamageChannels, NominalBullet,
    NominalBulletDamage, WeaponAction, WeaponActions, WeaponCombatBase,
};
use crate::catalog_query_session;
use crate::catalog_rows::staged::StagedCatalogRows;
use crate::catalog_v3::catalog_weapon_actions::WeaponActionKind;
use crate::resource_float::ResourceFloat32;
use crate::resource_number::ResourceNumber;
use crate::source_value_catalog::{SourceArenaOutput, SourcePayload};

#[cfg(test)]
#[path = "weapon_combat_bases_tests.rs"]
mod tests;

pub(super) const PATH: &str = "projections.weaponCombatBases";

pub(super) fn append(
    output: &mut StagedCatalogRows<'_>,
    owner_index: u32,
    source: &CombinedWeaponOwner<'_>,
    items: &RecordTargets,
    ammunition: &RecordTargets,
    cancel: Option<&CancelToken>,
) -> Result<(), ReducedError> {
    let mut actions = HashMap::new();
    for weapon in &source.actions {
        let component = ComponentKey::read(weapon.owner(), PATH)?;
        actions
            .try_reserve(weapon.action_nodes().len())
            .map_err(CatalogError::SourceUseAllocation)?;
        for action in weapon.action_nodes() {
            catalog_query_session::checkpoint(cancel)?;
            let ordinal = action.source_ordinal().value().ok_or_else(incomplete)?;
            let key = (component.ordinal, ordinal.get());
            if component.record != owner_index
                || actions.insert(key, Occurrence { weapon, action }).is_some()
            {
                return Err(incomplete());
            }
        }
    }
    for row in &source.combat.combat_bases {
        catalog_query_session::checkpoint(cancel)?;
        let physical = ComponentKey::read(row.owner(), PATH)?;
        if physical.record != owner_index {
            return Err(ReducedError::IncompleteScope(PATH));
        }
        items.verify(PATH, physical.record, physical.guid.get())?;
        let occurrence = row
            .action_source_value_ordinal()
            .map(|ordinal| {
                let index = ordinal.value().ok_or_else(incomplete)?.get();
                actions
                    .get(&(physical.ordinal, index))
                    .ok_or_else(incomplete)
            })
            .transpose()?;
        let output_row = Row::read(row, ammunition, occurrence)?;
        output.append(&output_row)?;
    }
    Ok(())
}

struct Occurrence<'read, 'source> {
    weapon: &'read WeaponActions<'source>,
    action: &'read WeaponAction<'source>,
}

const fn incomplete() -> ReducedError {
    ReducedError::IncompleteScope(PATH)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Row<'read> {
    #[serde(flatten)]
    owner: Component<'read>,
    formula_version: u8,
    units: &'read CombatUnits,
    mode_index: Cell<&'read u32>,
    action_source_value_ordinal: Option<Cell<&'read DecimalU64>>,
    action_source_type: Option<Cell<&'read str>>,
    ammunition_record_index: Option<Cell<&'read u32>>,
    model: Cell<Model<'read>>,
}

impl<'read> Row<'read> {
    fn read(
        row: &'read WeaponCombatBase<'_>,
        ammunition: &RecordTargets,
        occurrence: Option<&Occurrence<'read, '_>>,
    ) -> Result<Self, ReducedError> {
        let ammunition_record_index = optional(row.ammunition_record_index())?;
        if let Some(index) = ammunition_record_index.as_ref().and_then(|cell| cell.value) {
            ammunition.verify_index(PATH, *index)?;
        }
        Ok(Self {
            owner: row.owner().into(),
            formula_version: row.formula_version(),
            units: row.units(),
            mode_index: completeness::cell(PATH, row.mode_index())?,
            action_source_value_ordinal: optional(row.action_source_value_ordinal())?,
            action_source_type: optional(row.action_source_type())?
                .map(|cell| cell.map(|name| *name)),
            ammunition_record_index,
            model: completeness::cell(PATH, row.model())?
                .try_map(|model| Model::read(model, occurrence))?,
        })
    }
}

fn optional<T>(source: Option<&SourcedValue<T>>) -> Result<Option<Cell<&T>>, ReducedError> {
    source
        .map(|source| completeness::cell(PATH, source))
        .transpose()
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Model<'read> {
    NominalBullet {
        values: Box<Bullet<'read>>,
    },
    Burst {
        values: Box<Burst<'read>>,
    },
    Charge {
        values: Box<ChargeInputs<'read>>,
    },
    Conditional {
        values: Condition,
    },
    #[serde(untagged)]
    Outcome(&'read CombatModel),
}

impl<'read> Model<'read> {
    fn read(
        source: &'read CombatModel,
        occurrence: Option<&Occurrence<'read, '_>>,
    ) -> Result<Self, ReducedError> {
        if let Some(Occurrence { weapon, action }) = occurrence {
            match action.kind() {
                WeaponActionKind::Burst(burst) => {
                    return Ok(Self::Burst {
                        values: Box::new(Burst {
                            shot_count: completeness::cell(PATH, &burst.shot_count)?,
                            cooldown_time: quantity(&burst.cooldown_time)?,
                            shot: BurstShot::read(action, source)?,
                        }),
                    });
                }
                WeaponActionKind::Charged(charge) => {
                    return Ok(Self::Charge {
                        values: Box::new(ChargeInputs {
                            child: Child::read(weapon, charge.weapon_action())?,
                            charge_time: quantity(&charge.charge_time)?,
                            cooldown_time: quantity(&charge.cooldown_time)?,
                            interpolate_charge_bonus: completeness::cell(
                                PATH,
                                &charge.interpolate_charge_bonus,
                            )?,
                            fire_only_on_full_charge: completeness::cell(
                                PATH,
                                &charge.fire_only_on_full_charge,
                            )?,
                            max_charge_modifier: completeness::cell(
                                PATH,
                                &charge.max_charge_modifier,
                            )?
                            .try_map(ChargeModifier::read)?,
                        }),
                    });
                }
                WeaponActionKind::Conditional(condition)
                | WeaponActionKind::DynamicConditional(condition) => {
                    return Ok(Self::Conditional {
                        values: Condition::read(weapon, condition)?,
                    });
                }
                _ => {}
            }
        }
        match source {
            CombatModel::NominalBullet { values } => Ok(Self::NominalBullet {
                values: Box::new(Bullet::read(values)?),
            }),
            CombatModel::AmmoSelectionUnavailable
            | CombatModel::AmmoDefinitionUnavailable
            | CombatModel::ActionUnavailable
            | CombatModel::UnsupportedAction
            | CombatModel::Beam
            | CombatModel::ProjectileUnavailable
            | CombatModel::UnsupportedProjectile => Ok(Self::Outcome(source)),
            CombatModel::Burst | CombatModel::Charge | CombatModel::Conditional => {
                Err(incomplete())
            }
        }
    }
}

type Quantity = Cell<Number<'static>>;

fn quantity(value: &SourcedValue<ResourceFloat32>) -> Result<Quantity, ReducedError> {
    Ok(completeness::cell(PATH, value)?.map(Number::from))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ChargeInputs<'read> {
    #[serde(flatten)]
    child: Child,
    charge_time: Quantity,
    cooldown_time: Quantity,
    interpolate_charge_bonus: Cell<&'read bool>,
    fire_only_on_full_charge: Cell<&'read bool>,
    max_charge_modifier: Cell<ChargeModifier>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ChargeModifier {
    damage_multiplier: Quantity,
}

impl ChargeModifier {
    fn read(arena: &SourceArenaOutput<'_>) -> Result<Self, ReducedError> {
        let mut multiplier = None;
        for field in arena.roots() {
            if completeness::cell(PATH, field.name())?.value != Some(&"damageMultiplier") {
                continue;
            }
            if multiplier.is_some() {
                return Err(incomplete());
            }
            let node = arena.value(field.value()).ok_or_else(incomplete)?;
            let cell = completeness::cell(PATH, node.value())?;
            multiplier = Some(cell.try_map(|payload| match payload {
                SourcePayload::Number {
                    value: ResourceNumber::Single(value),
                } => Ok(Number::from(value)),
                _ => Err(incomplete()),
            })?);
        }
        Ok(Self {
            damage_multiplier: multiplier.unwrap_or(Cell {
                state: SourceValueState::Absent,
                value: None,
                contains_encrypted_source: None,
            }),
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Burst<'read> {
    shot_count: Cell<&'read u8>,
    cooldown_time: Quantity,
    #[serde(flatten)]
    shot: BurstShot<'read>,
}

#[derive(Serialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
enum BurstShot<'read> {
    Nominal(Box<Bullet<'read>>),
    Unavailable {
        fire_rate_rpm: Cell<&'read i32>,
        projectiles_per_discharge: Option<Cell<&'read i32>>,
        launcher_damage_multiplier: Option<Quantity>,
        projectile_outcome: &'read CombatModel,
    },
}

impl<'read> BurstShot<'read> {
    fn read(
        action: &'read WeaponAction<'_>,
        model: &'read CombatModel,
    ) -> Result<Self, ReducedError> {
        if let CombatModel::NominalBullet { values } = model {
            return Ok(Self::Nominal(Box::new(Bullet::read(values)?)));
        }
        let inputs = action.projectile_inputs();
        Ok(Self::Unavailable {
            fire_rate_rpm: completeness::cell(
                PATH,
                action.kind().fire_rate().ok_or_else(incomplete)?,
            )?,
            projectiles_per_discharge: optional(inputs.as_ref().map(|input| input.pellet_count))?,
            launcher_damage_multiplier: inputs
                .map(|input| quantity(input.damage_multiplier))
                .transpose()?,
            projectile_outcome: model,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Bullet<'read> {
    fire_rate_rpm: Cell<&'read i32>,
    projectiles_per_discharge: Cell<&'read i32>,
    launcher_damage_multiplier: Cell<Number<'read>>,
    nominal_flight_distance: Cell<Float<f64>>,
    damage: Cell<Damage>,
}

impl<'read> Bullet<'read> {
    fn read(bullet: &'read NominalBullet) -> Result<Self, ReducedError> {
        Ok(Self {
            fire_rate_rpm: completeness::cell(PATH, bullet.fire_rate_rpm())?,
            projectiles_per_discharge: completeness::cell(
                PATH,
                bullet.projectiles_per_discharge(),
            )?,
            launcher_damage_multiplier: completeness::cell(
                PATH,
                bullet.launcher_damage_multiplier(),
            )?
            .map(Number::from),
            nominal_flight_distance: number(bullet.nominal_flight_distance())?,
            damage: completeness::cell(PATH, bullet.damage())?.try_map(Damage::read)?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Damage {
    per_projectile: DamageChannels<Cell<Float<f64>>>,
    alpha: DamageChannels<Cell<Float<f64>>>,
    nominal_dps: DamageChannels<Cell<Float<f64>>>,
}

impl Damage {
    fn read(source: &NominalBulletDamage) -> Result<Self, ReducedError> {
        Ok(Self {
            per_projectile: source.per_projectile().as_ref().try_map(number)?,
            alpha: source.alpha().as_ref().try_map(number)?,
            nominal_dps: source.nominal_dps().as_ref().try_map(number)?,
        })
    }
}

fn number(value: &SourcedValue<f64>) -> Result<Cell<Float<f64>>, ReducedError> {
    Ok(completeness::cell(PATH, value)?.map(|value| Float::from(*value)))
}
