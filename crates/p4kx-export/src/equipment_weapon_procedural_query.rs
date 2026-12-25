// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective access to original weapon procedural animation and clip Records.

use p4kx_extraction::{Archive, CancelToken, DataForgeEntry};

use super::EquipmentSnapshot;
use super::component_query::equipment_component_query;
use super::procedural_definitions;
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};

pub use crate::catalog_v3::weapon_procedural_definitions::{
    WeaponProceduralAnimation, WeaponProceduralClip, WeaponProceduralClipSetup,
};

equipment_component_query!(
    procedural_definitions::Animations,
    WeaponProceduralAnimation,
    WeaponProceduralAnimationSnapshot,
    with_weapon_procedural_animations,
    with_weapon_procedural_animations_from
);
equipment_component_query!(
    procedural_definitions::Clips,
    WeaponProceduralClip,
    WeaponProceduralClipSnapshot,
    with_weapon_procedural_clips,
    with_weapon_procedural_clips_from
);
