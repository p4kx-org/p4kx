// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective reads of wake and thruster water interactions.

use p4kx_extraction::{Archive, CancelToken, DataForgeEntry};

use super::EquipmentSnapshot;
use super::component_query::equipment_component_query;
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use crate::catalog_v3::catalog_independent_configurations::water::{
    ThrusterWaterEffects, WaterWakes,
};

pub use crate::catalog_v3::catalog_independent_configurations::water::{
    ThrusterWater, WaterRange, WaterSource, WaterWake,
};

equipment_component_query!(
    WaterWakes,
    WaterWake,
    WaterWakeSnapshot,
    with_water_wakes,
    with_water_wakes_from
);
equipment_component_query!(
    ThrusterWaterEffects,
    ThrusterWater,
    ThrusterWaterSnapshot,
    with_thruster_water_effects,
    with_thruster_water_effects_from
);
