// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective access to original actor recoil configuration and modifier Records.

use p4kx_extraction::{Archive, CancelToken, DataForgeEntry};

use super::EquipmentSnapshot;
use super::component_query::equipment_component_query;
use super::procedural_definitions;
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};

pub use crate::catalog_v3::weapon_procedural_definitions::{
    ActorProceduralRecoilConfig, ActorProceduralRecoilModifier, ActorProceduralRecoilSetup,
    ActorStateFilter,
};

equipment_component_query!(
    procedural_definitions::ActorRecoilConfigs,
    ActorProceduralRecoilConfig,
    ActorProceduralRecoilConfigSnapshot,
    with_actor_procedural_recoil_configs,
    with_actor_procedural_recoil_configs_from
);
equipment_component_query!(
    procedural_definitions::ActorRecoilModifiers,
    ActorProceduralRecoilModifier,
    ActorProceduralRecoilModifierSnapshot,
    with_actor_procedural_recoil_modifiers,
    with_actor_procedural_recoil_modifiers_from
);
