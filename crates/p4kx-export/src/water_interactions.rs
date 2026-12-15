// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Physical water interactions in the ordered `StaticEntityClassData` array.

use p4kx_extraction::{SourceValueState, SourcedValue};
use schemars::JsonSchema;
use serde::Serialize;

use super::PhysicalComponents;
use crate::CatalogError;
use crate::catalog_table::CatalogTable;
use crate::catalog_v3::authored_fields::Observed;
use crate::catalog_v3::catalog_entity_component_read::ComponentKind;
use crate::catalog_v3::catalog_unit_source::UnitSource;
use crate::catalog_v3::component_sources::physical_component;
use crate::catalog_v3::item_component_owner::ComponentOwner;
use crate::export_field_inspection::ConfigurationInspection;
use crate::resource_float::ResourceFloat32;
use crate::schema_fields::every_field_required;
use crate::source_fields::FieldError;

pub use super::electrical_behavior::LightningRange as WaterRange;

const WAKE: ComponentKind = ComponentKind {
    source_type: "WakeMFXEntityParams",
    inspection: ConfigurationInspection::WaterWake,
};
const THRUSTER: ComponentKind = ComponentKind {
    source_type: "ThrusterMFXEntityParams",
    inspection: ConfigurationInspection::ThrusterWater,
};
const SPEED: &str = "speedRange";
const FOAM: &str = "foamRange";
const NOISE: &str = "foamNoiseStrength";
const WIDTH: &str = "foamWidthExponent";
const HIT_DEPTH: &str = "hitDepthRange";
const SIZE: &str = "waterSimSize";
const CUTOFF: &str = "cutoffSpeed";

physical_component!(WaterWakes, WaterWake, WAKE);
physical_component!(ThrusterWaterEffects, ThrusterWater, THRUSTER);

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub(super) struct WaterTables<'source> {
    water_wakes: CatalogTable<WaterWake<'source>>,
    thruster_water_effects: CatalogTable<ThrusterWater<'source>>,
}

impl<'source> WaterTables<'source> {
    pub(super) fn read(
        components: &mut PhysicalComponents<'_, '_, 'source>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            water_wakes: components.table(WAKE, WaterWake::read)?,
            thruster_water_effects: components.table(THRUSTER, ThrusterWater::read)?,
        })
    }
}

/// Physical owner, array slot and remaining members of a water interaction.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct WaterSource<'source> {
    /// The component ordinal indexes the complete `StaticEntityClassData` array.
    #[serde(flatten)]
    pub owner: ComponentOwner,
    /// Original path of the entity or thruster item.
    pub owner_record_path: SourcedValue<&'source str>,
    /// Concrete type and members outside the typed fields.
    #[serde(flatten)]
    pub source: UnitSource<'source>,
}

impl<'source> WaterSource<'source> {
    fn read(
        owner: ComponentOwner,
        fields: Observed<'_, '_, '_, 'source>,
        projected: impl IntoIterator<Item = (&'static str, SourceValueState)>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            owner,
            owner_record_path: fields.owner_record_path()?,
            source: UnitSource::read(fields, projected)?,
        })
    }
}

/// Authored wake parameters of one entity.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct WaterWake<'source> {
    /// Physical origin of the wake.
    #[serde(flatten)]
    pub source: WaterSource<'source>,
    /// Speed interval for wake formation.
    pub speed_range: SourcedValue<WaterRange<'source>>,
    /// Authored foam interval.
    pub foam_range: SourcedValue<WaterRange<'source>>,
    /// Foam noise strength.
    pub foam_noise_strength: SourcedValue<ResourceFloat32>,
    /// Exponent of the foam width response.
    pub foam_width_exponent: SourcedValue<ResourceFloat32>,
    /// Depth interval of wake hits.
    pub hit_depth_range: SourcedValue<WaterRange<'source>>,
    /// Size of the water simulation.
    pub water_sim_size: SourcedValue<ResourceFloat32>,
}

impl<'source> WaterWake<'source> {
    fn read(
        owner: ComponentOwner,
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let mut range = |name| fields.declared_class_to(name, "Range", notes, WaterRange::read);
        let speed_range = range(SPEED)?;
        let foam_range = range(FOAM)?;
        let hit_depth_range = range(HIT_DEPTH)?;
        let foam_noise_strength = fields.single(NOISE, notes)?;
        let foam_width_exponent = fields.single(WIDTH, notes)?;
        let water_sim_size = fields.single(SIZE, notes)?;
        let source = WaterSource::read(
            owner,
            fields,
            [
                (SPEED, speed_range.state()),
                (FOAM, foam_range.state()),
                (NOISE, foam_noise_strength.state()),
                (WIDTH, foam_width_exponent.state()),
                (HIT_DEPTH, hit_depth_range.state()),
                (SIZE, water_sim_size.state()),
            ],
        )?;
        Ok(Self {
            source,
            speed_range,
            foam_range,
            foam_noise_strength,
            foam_width_exponent,
            hit_depth_range,
            water_sim_size,
        })
    }
}

/// Water interaction of one physical thruster item.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct ThrusterWater<'source> {
    /// Physical origin of the interaction.
    #[serde(flatten)]
    pub source: WaterSource<'source>,
    /// Speed above which the thruster ceases to disturb water.
    pub cutoff_speed: SourcedValue<ResourceFloat32>,
}

impl<'source> ThrusterWater<'source> {
    fn read(
        owner: ComponentOwner,
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let cutoff_speed = fields.single(CUTOFF, notes)?;
        Ok(Self {
            source: WaterSource::read(owner, fields, [(CUTOFF, cutoff_speed.state())])?,
            cutoff_speed,
        })
    }
}
