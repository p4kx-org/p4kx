// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{SourceValueState, SourcedValue};
use schemars::JsonSchema;
use serde::Serialize;

use crate::CatalogError;
use crate::catalog_v3::authored_fields::Observed;
use crate::resource_float::ResourceFloat32;
use crate::schema_fields::every_field_required;
use crate::source_fields::FieldError;
use crate::source_value_catalog::SourceArenaOutput;

type RecoilFields = [(&'static str, SourceValueState); 3];

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub(crate) struct MiningAction<'source> {
    pub(crate) scanning_always_active: SourcedValue<bool>,
    authored: SourceArenaOutput<'source>,
}

impl<'source> MiningAction<'source> {
    pub(super) fn read(
        source: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
        recoil: RecoilFields,
    ) -> Result<Self, CatalogError> {
        let scanning_always_active = source.boolean("scanningAlwaysActive", notes)?;
        let authored = source.authored_members_except(
            std::iter::once(("scanningAlwaysActive", scanning_always_active.state())).chain(recoil),
        )?;
        Ok(Self {
            scanning_always_active,
            authored,
        })
    }
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub(crate) struct GatheringBeamAction<'source> {
    pub(crate) collection_rate: SourcedValue<ResourceFloat32>,
    pub(crate) energy_draw: SourcedValue<ResourceFloat32>,
    authored: SourceArenaOutput<'source>,
}

impl<'source> GatheringBeamAction<'source> {
    pub(super) fn read(
        source: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
        recoil: RecoilFields,
    ) -> Result<Self, CatalogError> {
        let collection_rate = source.single("collectionRate", notes)?;
        let energy_draw = source.single("energyDraw", notes)?;
        let authored = source.authored_members_except(
            [
                ("collectionRate", collection_rate.state()),
                ("energyDraw", energy_draw.state()),
            ]
            .into_iter()
            .chain(recoil),
        )?;
        Ok(Self {
            collection_rate,
            energy_draw,
            authored,
        })
    }
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub(crate) struct HealingBeamAction<'source> {
    pub(crate) hit_type: SourcedValue<&'source str>,
    pub(crate) healing_mode: SourcedValue<&'source str>,
    #[serde(rename = "mSCUPerSec")]
    pub(crate) m_scu_per_sec: SourcedValue<ResourceFloat32>,
    pub(crate) battery_drain_per_sec: SourcedValue<ResourceFloat32>,
    authored: SourceArenaOutput<'source>,
}

impl<'source> HealingBeamAction<'source> {
    pub(super) fn read(
        source: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
        recoil: RecoilFields,
    ) -> Result<Self, CatalogError> {
        let hit_type = source.borrowed_string("hitType", notes)?;
        let healing_mode = source.borrowed_declared_enum("healingMode", notes)?;
        let m_scu_per_sec = source.single("mSCUPerSec", notes)?;
        let battery_drain_per_sec = source.single("batteryDrainPerSec", notes)?;
        let authored = source.authored_members_except(
            [
                ("hitType", hit_type.state()),
                ("healingMode", healing_mode.state()),
                ("mSCUPerSec", m_scu_per_sec.state()),
                ("batteryDrainPerSec", battery_drain_per_sec.state()),
            ]
            .into_iter()
            .chain(recoil),
        )?;
        Ok(Self {
            hit_type,
            healing_mode,
            m_scu_per_sec,
            battery_drain_per_sec,
            authored,
        })
    }
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub(crate) struct SalvageRepairAction<'source> {
    pub(crate) hit_type: SourcedValue<&'source str>,
    pub(crate) salvage_repair_mode: SourcedValue<&'source str>,
    pub(crate) max_health_repair_rate: SourcedValue<ResourceFloat32>,
    pub(crate) max_damage_map_repair_rate: SourcedValue<ResourceFloat32>,
    pub(crate) material_efficiency: SourcedValue<ResourceFloat32>,
    authored: SourceArenaOutput<'source>,
}

impl<'source> SalvageRepairAction<'source> {
    pub(super) fn read(
        source: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
        recoil: RecoilFields,
    ) -> Result<Self, CatalogError> {
        let hit_type = source.borrowed_string("hitType", notes)?;
        let salvage_repair_mode = source.borrowed_declared_enum("salvageRepairMode", notes)?;
        let max_health_repair_rate = source.single("maxHealthRepairRate", notes)?;
        let max_damage_map_repair_rate = source.single("maxDamageMapRepairRate", notes)?;
        let material_efficiency = source.single("materialEfficiency", notes)?;
        let authored = source.authored_members_except(
            [
                ("hitType", hit_type.state()),
                ("salvageRepairMode", salvage_repair_mode.state()),
                ("maxHealthRepairRate", max_health_repair_rate.state()),
                ("maxDamageMapRepairRate", max_damage_map_repair_rate.state()),
                ("materialEfficiency", material_efficiency.state()),
            ]
            .into_iter()
            .chain(recoil),
        )?;
        Ok(Self {
            hit_type,
            salvage_repair_mode,
            max_health_repair_rate,
            max_damage_map_repair_rate,
            material_efficiency,
            authored,
        })
    }
}
