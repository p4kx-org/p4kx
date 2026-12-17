// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Physical actor configurations for wind response and status effects.

use schemars::JsonSchema;
use serde::Serialize;

use super::PhysicalComponents;
use crate::CatalogError;
use crate::catalog_table::CatalogTable;
use crate::export_field_inspection::ConfigurationInspection;
use crate::schema_fields::every_field_required;

#[path = "actor_environment_movement.rs"]
mod movement;
#[path = "actor_environment_status.rs"]
mod status;
#[path = "actor_environment_wind.rs"]
mod wind;

pub use super::electrical_behavior::LightningRange as WindForceRange;
pub use movement::{ActorMovementModifiers, ExternalForceModifiers, WindMovementModifiers};
pub use status::{
    ActorEffectSetup, ActorEffectTrigger, ActorEffectValue, ActorStat, ActorStatus,
    ActorStatusEffects,
};
pub use wind::{ActorForceReactions, SustainedForceConfig, WindImpulseConfig};

pub(crate) const FORCE_REACTIONS: &str = "SActorForceReactionsDef";
pub(crate) const MOVEMENT_MODIFIERS: &str = "ActorMovementModifiers";
pub(crate) const STATUS_EFFECTS: &str = "ActorStatusComponent";

#[derive(Debug, Serialize, JsonSchema)]
#[schemars(transform = every_field_required)]
pub(super) struct ActorEnvironmentTables<'source> {
    #[serde(rename = "actorForceReactions")]
    force_reactions: CatalogTable<ActorForceReactions<'source>>,
    #[serde(rename = "actorMovementModifiers")]
    movement_modifiers: CatalogTable<ActorMovementModifiers<'source>>,
    #[serde(rename = "actorStatusEffects")]
    status_effects: CatalogTable<ActorStatusEffects<'source>>,
}

impl<'source> ActorEnvironmentTables<'source> {
    pub(super) fn read(
        components: &mut PhysicalComponents<'_, '_, 'source>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            force_reactions: components.definition_table(
                FORCE_REACTIONS,
                ConfigurationInspection::ActorForceReactions,
                ActorForceReactions::read,
            )?,
            movement_modifiers: components.definition_table(
                MOVEMENT_MODIFIERS,
                ConfigurationInspection::ActorMovementModifiers,
                ActorMovementModifiers::read,
            )?,
            status_effects: components.definition_table(
                STATUS_EFFECTS,
                ConfigurationInspection::ActorStatusEffects,
                ActorStatusEffects::read,
            )?,
        })
    }
}

#[cfg(test)]
#[path = "actor_environment_tests.rs"]
mod tests;
