// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde::Serialize;

use super::{Cell, PATH, Quantity, ReducedError, completeness, quantity, text};
use crate::catalog_queries::equipment::{DistanceUnit, DpsUnit};
use crate::catalog_v3::catalog_weapon_actions::{BeamAction, BeamDamageInputs, TractorBeamAction};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Beam<'read> {
    hit_type: Cell<&'read str>,
    damage_per_second: Cell<BeamDamage<'read>>,
    damage_per_second_unit: DpsUnit,
    full_damage_range: Quantity,
    full_damage_range_unit: DistanceUnit,
    zero_damage_range: Quantity,
    zero_damage_range_unit: DistanceUnit,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BeamDamage<'read> {
    source_type: Cell<&'read str>,
    #[serde(flatten)]
    inputs: DamageInputs,
}

#[derive(Serialize)]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum DamageInputs {
    Base,
    Channels(Box<Channels>),
    Parameters { damage_total: Quantity },
    Authored,
}

impl DamageInputs {
    fn read(source: &BeamDamageInputs<'_>) -> Result<Self, ReducedError> {
        Ok(match source {
            BeamDamageInputs::Base => Self::Base,
            BeamDamageInputs::Channels(channels) => {
                let channels = channels.channels();
                Self::Channels(Box::new(Channels {
                    physical: quantity(channels.physical())?,
                    energy: quantity(channels.energy())?,
                    distortion: quantity(channels.distortion())?,
                    thermal: quantity(channels.thermal())?,
                    biochemical: quantity(channels.biochemical())?,
                    stun: quantity(channels.stun())?,
                }))
            }
            BeamDamageInputs::Parameters(parameters) => Self::Parameters {
                damage_total: quantity(parameters.damage_total())?,
            },
            BeamDamageInputs::Authored => Self::Authored,
        })
    }
}

#[derive(Serialize)]
struct Channels {
    physical: Quantity,
    energy: Quantity,
    distortion: Quantity,
    thermal: Quantity,
    biochemical: Quantity,
    stun: Quantity,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Tractor {
    min_force: Quantity,
    max_force: Quantity,
    min_distance: Quantity,
    max_distance: Quantity,
    full_strength_distance: Quantity,
    max_volume: Quantity,
}

impl<'read> Beam<'read> {
    pub(super) fn read(beam: &'read BeamAction<'_>) -> Result<Self, ReducedError> {
        Ok(Self {
            hit_type: text(beam.hit_type())?,
            damage_per_second: completeness::cell(PATH, beam.damage_per_second())?.try_map(
                |damage| -> Result<_, ReducedError> {
                    Ok(BeamDamage {
                        source_type: text(damage.source_type())?,
                        inputs: DamageInputs::read(damage.inputs())?,
                    })
                },
            )?,
            damage_per_second_unit: DpsUnit::DamagePointsPerSecond,
            full_damage_range: quantity(beam.full_damage_range())?,
            full_damage_range_unit: DistanceUnit::Metres,
            zero_damage_range: quantity(beam.zero_damage_range())?,
            zero_damage_range_unit: DistanceUnit::Metres,
        })
    }
}
impl Tractor {
    pub(super) fn read(beam: &TractorBeamAction<'_>) -> Result<Self, ReducedError> {
        Ok(Self {
            min_force: quantity(beam.min_force())?,
            max_force: quantity(beam.max_force())?,
            min_distance: quantity(beam.min_distance())?,
            max_distance: quantity(beam.max_distance())?,
            full_strength_distance: quantity(beam.full_strength_distance())?,
            max_volume: quantity(beam.max_volume())?,
        })
    }
}
