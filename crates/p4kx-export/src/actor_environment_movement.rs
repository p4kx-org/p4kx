// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use schemars::JsonSchema;
use serde::Serialize;

use crate::CatalogError;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_v3::authored_fields::Observed;
use crate::catalog_v3::catalog_unit_source::UnitSource;
use crate::resource_float::ResourceFloat32;
use crate::schema_fields::every_field_required;
use crate::source_fields::FieldError;
use crate::source_value_catalog::SourceArenaOutput;

const EXTERNAL: &str = "externalForceModifiers";
const WIND: &str = "wind";

/// Physical movement Record with modifiers applied by external forces.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct ActorMovementModifiers<'source> {
    source: CanonicalRecordHeader<'source>,
    external_force_modifiers: SourcedValue<ExternalForceModifiers<'source>>,
    additional_fields: SourceArenaOutput<'source>,
}

impl<'source> ActorMovementModifiers<'source> {
    /// Borrows the physical owner of the movement settings.
    #[must_use]
    pub const fn source(&self) -> &CanonicalRecordHeader<'source> {
        &self.source
    }

    /// Borrows the original modifiers for external forces.
    #[must_use]
    pub const fn external_force_modifiers(&self) -> &SourcedValue<ExternalForceModifiers<'source>> {
        &self.external_force_modifiers
    }

    /// Borrows original members outside the typed movement settings.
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
        let external_force_modifiers = fields.declared_class_to(
            EXTERNAL,
            "ActorExternalForceMovementModifiers",
            notes,
            ExternalForceModifiers::read,
        )?;
        let additional_fields =
            fields.authored_members_except([(EXTERNAL, external_force_modifiers.state())])?;
        Ok(Self {
            source,
            external_force_modifiers,
            additional_fields,
        })
    }
}

/// External inputs to an actor's movement configuration.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct ExternalForceModifiers<'source> {
    /// Concrete type and remaining members, including the independent G-force modifier.
    #[serde(flatten)]
    pub source: UnitSource<'source>,
    /// Original movement modifiers specific to wind.
    pub wind: SourcedValue<WindMovementModifiers<'source>>,
}

impl<'source> ExternalForceModifiers<'source> {
    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let wind = fields.declared_class_to(
            WIND,
            "ActorForceMovementModifierConfig",
            notes,
            WindMovementModifiers::read,
        )?;
        let source = UnitSource::read(fields, [(WIND, wind.state())])?;
        Ok(Self { source, wind })
    }
}

/// Authored slowdown and sprint thresholds for wind.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct WindMovementModifiers<'source> {
    /// Concrete type and any unprojected modifier members.
    #[serde(flatten)]
    pub source: UnitSource<'source>,
    /// Wind smoothing duration for movement.
    pub force_smooth_duration: SourcedValue<ResourceFloat32>,
    /// Minimum angle of the slowdown interval.
    pub min_angle_for_slowdown: SourcedValue<ResourceFloat32>,
    /// Maximum angle of the slowdown interval.
    pub max_angle_for_slowdown: SourcedValue<ResourceFloat32>,
    /// Minimum force magnitude of the slowdown interval.
    pub min_magnitude_for_slowdown: SourcedValue<ResourceFloat32>,
    /// Maximum force magnitude of the slowdown interval.
    pub max_magnitude_for_slowdown: SourcedValue<ResourceFloat32>,
    /// Speed multiplier applied to movement during slowdown.
    pub force_slowdown_speed_multiplier: SourcedValue<ResourceFloat32>,
    /// Minimum magnitude for disabling sprint.
    pub min_magnitude_to_disable_sprint: SourcedValue<ResourceFloat32>,
    /// Maximum angle for disabling sprint.
    pub max_angle_to_disable_sprint: SourcedValue<ResourceFloat32>,
}

impl<'source> WindMovementModifiers<'source> {
    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        const DURATION: &str = "forceSmoothDuration";
        const MIN_ANGLE: &str = "minAngleForSlowdown";
        const MAX_ANGLE: &str = "maxAngleForSlowdown";
        const MIN_MAGNITUDE: &str = "minMagnitudeForSlowdown";
        const MAX_MAGNITUDE: &str = "maxMagnitudeForSlowdown";
        const MULTIPLIER: &str = "forceSlowdownSpeedMultiplier";
        const SPRINT_MAGNITUDE: &str = "minMagnitudeToDisableSprint";
        const SPRINT_ANGLE: &str = "maxAngleToDisableSprint";
        let force_smooth_duration = fields.single(DURATION, notes)?;
        let min_angle_for_slowdown = fields.single(MIN_ANGLE, notes)?;
        let max_angle_for_slowdown = fields.single(MAX_ANGLE, notes)?;
        let min_magnitude_for_slowdown = fields.single(MIN_MAGNITUDE, notes)?;
        let max_magnitude_for_slowdown = fields.single(MAX_MAGNITUDE, notes)?;
        let force_slowdown_speed_multiplier = fields.single(MULTIPLIER, notes)?;
        let min_magnitude_to_disable_sprint = fields.single(SPRINT_MAGNITUDE, notes)?;
        let max_angle_to_disable_sprint = fields.single(SPRINT_ANGLE, notes)?;
        let source = UnitSource::read(
            fields,
            [
                (DURATION, force_smooth_duration.state()),
                (MIN_ANGLE, min_angle_for_slowdown.state()),
                (MAX_ANGLE, max_angle_for_slowdown.state()),
                (MIN_MAGNITUDE, min_magnitude_for_slowdown.state()),
                (MAX_MAGNITUDE, max_magnitude_for_slowdown.state()),
                (MULTIPLIER, force_slowdown_speed_multiplier.state()),
                (SPRINT_MAGNITUDE, min_magnitude_to_disable_sprint.state()),
                (SPRINT_ANGLE, max_angle_to_disable_sprint.state()),
            ],
        )?;
        Ok(Self {
            source,
            force_smooth_duration,
            min_angle_for_slowdown,
            max_angle_for_slowdown,
            min_magnitude_for_slowdown,
            max_magnitude_for_slowdown,
            force_slowdown_speed_multiplier,
            min_magnitude_to_disable_sprint,
            max_angle_to_disable_sprint,
        })
    }
}
