// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use schemars::JsonSchema;
use serde::Serialize;

use super::WindForceRange;
use crate::CatalogError;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_v3::authored_fields::Observed;
use crate::catalog_v3::catalog_unit_source::UnitSource;
use crate::resource_float::ResourceFloat32;
use crate::schema_fields::every_field_required;
use crate::source_fields::FieldError;
use crate::source_value_catalog::SourceArenaOutput;

const SUSTAINED: &str = "sustainedForceConfig";
const LEAN: &str = "windToLeanForceRange";
const IMPULSE: &str = "windImpulseConfig";

/// Physical force reaction Record with its sustained wind response.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct ActorForceReactions<'source> {
    source: CanonicalRecordHeader<'source>,
    sustained_force_config: SourcedValue<SustainedForceConfig<'source>>,
    additional_fields: SourceArenaOutput<'source>,
}

impl<'source> ActorForceReactions<'source> {
    /// Borrows the physical owner of the reaction settings.
    #[must_use]
    pub const fn source(&self) -> &CanonicalRecordHeader<'source> {
        &self.source
    }

    /// Borrows the original sustained-force declaration.
    #[must_use]
    pub const fn sustained_force_config(&self) -> &SourcedValue<SustainedForceConfig<'source>> {
        &self.sustained_force_config
    }

    /// Borrows the original members outside the typed force settings.
    #[must_use]
    pub const fn additional_fields(&self) -> &SourceArenaOutput<'source> {
        &self.additional_fields
    }

    pub(in crate::catalog_v3) fn read(
        _: &'source str,
        source: CanonicalRecordHeader<'source>,
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let sustained_force_config = fields.declared_class_to(
            SUSTAINED,
            "SActorForceReactionSustainedForceDef",
            notes,
            SustainedForceConfig::read,
        )?;
        let additional_fields =
            fields.authored_members_except([(SUSTAINED, sustained_force_config.state())])?;
        Ok(Self {
            source,
            sustained_force_config,
            additional_fields,
        })
    }
}

/// Authored wind response within the sustained-force configuration.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct SustainedForceConfig<'source> {
    /// Concrete type and remaining members, including the independent G-force response.
    #[serde(flatten)]
    pub source: UnitSource<'source>,
    /// Original wind range used for leaning.
    pub wind_to_lean_force_range: SourcedValue<WindForceRange<'source>>,
    /// Wind-specific impulse settings.
    pub wind_impulse_config: SourcedValue<WindImpulseConfig<'source>>,
}

impl<'source> SustainedForceConfig<'source> {
    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let wind_to_lean_force_range =
            fields.declared_class_to(LEAN, "Range", notes, WindForceRange::read)?;
        let wind_impulse_config = fields.declared_class_to(
            IMPULSE,
            "SActorForceReactionSustainedImpulseDef",
            notes,
            WindImpulseConfig::read,
        )?;
        let source = UnitSource::read(
            fields,
            [
                (LEAN, wind_to_lean_force_range.state()),
                (IMPULSE, wind_impulse_config.state()),
            ],
        )?;
        Ok(Self {
            source,
            wind_to_lean_force_range,
            wind_impulse_config,
        })
    }
}

/// The wind contribution to a sustained impulse.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct WindImpulseConfig<'source> {
    /// Concrete type and remaining impulse members.
    #[serde(flatten)]
    pub source: UnitSource<'source>,
    /// Whether this impulse is enabled in the Record.
    pub enabled: SourcedValue<bool>,
    /// Authored smoothing duration before impulse evaluation.
    pub force_smoothing_duration: SourcedValue<ResourceFloat32>,
    /// Authored minimum force for triggering an impulse.
    pub min_force_to_trigger_impulse: SourcedValue<ResourceFloat32>,
}

impl<'source> WindImpulseConfig<'source> {
    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        const ENABLED: &str = "enabled";
        const SMOOTHING: &str = "forceSmoothingDuration";
        const TRIGGER: &str = "minForceToTriggerImpulse";
        let enabled = fields.boolean(ENABLED, notes)?;
        let force_smoothing_duration = fields.single(SMOOTHING, notes)?;
        let min_force_to_trigger_impulse = fields.single(TRIGGER, notes)?;
        let source = UnitSource::read(
            fields,
            [
                (ENABLED, enabled.state()),
                (SMOOTHING, force_smoothing_duration.state()),
                (TRIGGER, min_force_to_trigger_impulse.state()),
            ],
        )?;
        Ok(Self {
            source,
            enabled,
            force_smoothing_duration,
            min_force_to_trigger_impulse,
        })
    }
}
