// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::CancelToken;
use serde::Serialize;

use super::ReducedError;
use super::cargo_measurements::Dimensions;
use super::cell::Cell;
use super::completeness;
use super::component::{self, Component, ComponentKey};
use super::loadout_fields::{self, Scalar};
use super::selected_tables::SelectedTables;
use crate::catalog_queries::equipment::flight::{Ifcs, IfcsAfterburner, Thruster};
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};

#[cfg(test)]
#[path = "flight_tests.rs"]
mod tests;

pub(super) const IFCS: &str = "configurations.ifcs";
pub(super) const THRUSTERS: &str = "configurations.thrusters";

pub(super) fn stage(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
    tables: &mut SelectedTables,
) -> Result<(), ReducedError> {
    let limits = parsed.with_ifcs(CatalogRecordSelection::All, cancel, |snapshot| {
        component::stage_selected(IFCS, &snapshot, scratch, cancel, Controller::read)
    })??;
    tables.table(IFCS, limits)?;
    let thrust = parsed.with_thrusters(CatalogRecordSelection::All, cancel, |snapshot| {
        component::stage_selected(THRUSTERS, &snapshot, scratch, cancel, Engine::read)
    })??;
    tables.table(THRUSTERS, thrust)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Controller<'read> {
    #[serde(flatten)]
    owner: Component<'read>,
    scm_speed: Scalar,
    max_speed: Scalar,
    boost_speed_forward: Scalar,
    boost_speed_backward: Scalar,
    max_angular_velocity: Cell<Dimensions>,
    afterburner: Cell<Burn>,
    afterburner_new: Cell<Burn>,
}

impl<'read> Controller<'read> {
    fn read(original: &'read Ifcs<'_>) -> Result<Self, ReducedError> {
        ComponentKey::read(original.owner(), IFCS)?;
        let limits = &original.limits;
        let dynamics = &original.dynamics;
        Ok(Self {
            owner: original.owner().into(),
            scm_speed: loadout_fields::scalar(IFCS, &limits.scm_speed)?,
            max_speed: loadout_fields::scalar(IFCS, &limits.max_speed)?,
            boost_speed_forward: loadout_fields::scalar(IFCS, &limits.boost_speed_forward)?,
            boost_speed_backward: loadout_fields::scalar(IFCS, &limits.boost_speed_backward)?,
            max_angular_velocity: loadout_fields::vector(IFCS, &limits.max_angular_velocity)?,
            afterburner: completeness::cell(IFCS, &dynamics.afterburner)?.try_map(Burn::read)?,
            afterburner_new: completeness::cell(IFCS, &dynamics.afterburner_new)?
                .try_map(Burn::read)?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Burn {
    afterburn_ang_velocity_multiplier: Cell<Dimensions>,
    capacitor_max: Scalar,
    capacitor_regen_per_sec: Scalar,
    capacitor_regen_delay_after_use: Scalar,
    capacitor_afterburner_idle_cost: Scalar,
    capacitor_afterburner_linear_cost: Scalar,
    capacitor_afterburner_angular_cost: Scalar,
}

impl Burn {
    fn read(original: &IfcsAfterburner<'_>) -> Result<Self, ReducedError> {
        let cap = &original.capacitor;
        Ok(Self {
            afterburn_ang_velocity_multiplier: loadout_fields::vector(
                IFCS,
                &original.response.ang_velocity_multiplier,
            )?,
            capacitor_max: loadout_fields::scalar(IFCS, &cap.max)?,
            capacitor_regen_per_sec: loadout_fields::scalar(IFCS, &cap.regen_per_sec)?,
            capacitor_regen_delay_after_use: loadout_fields::scalar(
                IFCS,
                &cap.regen_delay_after_use,
            )?,
            capacitor_afterburner_idle_cost: loadout_fields::scalar(
                IFCS,
                &cap.afterburner_idle_cost,
            )?,
            capacitor_afterburner_linear_cost: loadout_fields::scalar(
                IFCS,
                &cap.afterburner_linear_cost,
            )?,
            capacitor_afterburner_angular_cost: loadout_fields::scalar(
                IFCS,
                &cap.afterburner_angular_cost,
            )?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Engine<'read> {
    #[serde(flatten)]
    owner: Component<'read>,
    thrust_capacity: Scalar,
    thrust_capacity_new: Scalar,
    thruster_type: Cell<&'read str>,
}

impl<'read> Engine<'read> {
    fn read(original: &'read Thruster<'_>) -> Result<Self, ReducedError> {
        ComponentKey::read(original.owner(), THRUSTERS)?;
        let operating = &original.operating;
        Ok(Self {
            owner: original.owner().into(),
            thrust_capacity: loadout_fields::scalar(THRUSTERS, &operating.thrust_capacity)?,
            thrust_capacity_new: loadout_fields::scalar(THRUSTERS, &operating.thrust_capacity_new)?,
            thruster_type: completeness::cell(THRUSTERS, &operating.thruster_type)?.map(|s| *s),
        })
    }
}
