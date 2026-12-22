// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use schemars::JsonSchema;
use serde::Serialize;

use super::Observed;
use crate::CatalogError;
use crate::resource_float::ResourceFloat32;
use crate::schema_fields::every_field_required;
use crate::source_fields::FieldError;

/// Authored regeneration requests and limits on one weapon component.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct WeaponRegenConsumerParams {
    /// Initial regeneration per second.
    pub initial_regen_per_sec: SourcedValue<ResourceFloat32>,
    /// Maximum regeneration per second.
    pub max_regen_per_sec: SourcedValue<ResourceFloat32>,
    /// Requested regeneration per second.
    pub requested_regen_per_sec: SourcedValue<ResourceFloat32>,
    /// Maximum ammunition load.
    pub max_ammo_load: SourcedValue<ResourceFloat32>,
    /// Requested ammunition load.
    pub requested_ammo_load: SourcedValue<ResourceFloat32>,
    /// Regeneration cooldown.
    pub regeneration_cooldown: SourcedValue<ResourceFloat32>,
    /// Regeneration cost of one bullet.
    pub regeneration_cost_per_bullet: SourcedValue<ResourceFloat32>,
}

impl WeaponRegenConsumerParams {
    pub(super) fn read(
        source: Observed<'_, '_, '_, '_>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            initial_regen_per_sec: source.single("initialRegenPerSec", notes)?,
            max_regen_per_sec: source.single("maxRegenPerSec", notes)?,
            requested_regen_per_sec: source.single("requestedRegenPerSec", notes)?,
            max_ammo_load: source.single("maxAmmoLoad", notes)?,
            requested_ammo_load: source.single("requestedAmmoLoad", notes)?,
            regeneration_cooldown: source.single("regenerationCooldown", notes)?,
            regeneration_cost_per_bullet: source.single("regenerationCostPerBullet", notes)?,
        })
    }
}
