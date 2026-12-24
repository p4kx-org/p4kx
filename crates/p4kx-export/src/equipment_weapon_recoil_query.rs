// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selects recoil definitions by the physical targets of weapon action links.

use p4kx_extraction::{Archive, CancelToken, DataForgeEntry};

use super::EquipmentSnapshot;
use super::component_query::equipment_component_query;
use super::procedural_definitions;
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};

pub use crate::catalog_v3::weapon_action_recoil_definitions::WeaponActionRecoilDefinition;

equipment_component_query!(
    procedural_definitions::ActionRecoil,
    WeaponActionRecoilDefinition,
    WeaponRecoilSnapshot,
    with_weapon_recoil_definitions,
    with_weapon_recoil_definitions_from
);
