// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde::Serialize;

use super::ReducedError;
use super::loadout_fields::{self, Scalar};
use super::weapon_actions::PATH;
use crate::catalog_queries::equipment::WeaponRegenConsumerParams;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Regen {
    initial_regen_per_sec: Scalar,
    max_regen_per_sec: Scalar,
    requested_regen_per_sec: Scalar,
    max_ammo_load: Scalar,
    requested_ammo_load: Scalar,
    regeneration_cooldown: Scalar,
    regeneration_cost_per_bullet: Scalar,
}

impl Regen {
    pub(super) fn read(original: &WeaponRegenConsumerParams) -> Result<Self, ReducedError> {
        Ok(Self {
            initial_regen_per_sec: loadout_fields::scalar(PATH, &original.initial_regen_per_sec)?,
            max_regen_per_sec: loadout_fields::scalar(PATH, &original.max_regen_per_sec)?,
            requested_regen_per_sec: loadout_fields::scalar(
                PATH,
                &original.requested_regen_per_sec,
            )?,
            max_ammo_load: loadout_fields::scalar(PATH, &original.max_ammo_load)?,
            requested_ammo_load: loadout_fields::scalar(PATH, &original.requested_ammo_load)?,
            regeneration_cooldown: loadout_fields::scalar(PATH, &original.regeneration_cooldown)?,
            regeneration_cost_per_bullet: loadout_fields::scalar(
                PATH,
                &original.regeneration_cost_per_bullet,
            )?,
        })
    }
}
