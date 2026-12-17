// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use schemars::JsonSchema;
use serde::Serialize;

use crate::CatalogError;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_v3::authored_fields::{self, Observed};
use crate::catalog_v3::catalog_unit_source::UnitSource;
use crate::resource_float::ResourceFloat32;
use crate::schema_fields::every_field_required;
use crate::source_fields::FieldError;
use crate::source_value_catalog::SourceArenaOutput;

const STATS: &str = "actorStats";
const STAT_TYPE: &str = "statType";
const SETUP: &str = "effectSetup";
const STATUSES: &str = "actorStatuses";
const STATUS_TYPE: &str = "actorStatusType";
const TRIGGERS: &str = "statusEffectTriggers";
const EFFECT_TYPE: &str = "statusEffectType";
const MIN_THRESHOLD: &str = "triggerMinThreshold";
const MAX_THRESHOLD: &str = "triggerMaxThreshold";
const VALUE: &str = "value";

/// Physical status component with its ordered actor statistics.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct ActorStatusEffects<'source> {
    source: CanonicalRecordHeader<'source>,
    actor_stats: SourcedValue<Vec<SourcedValue<ActorStat<'source>>>>,
    additional_fields: SourceArenaOutput<'source>,
}

impl<'source> ActorStatusEffects<'source> {
    /// Borrows the physical owner of the status settings.
    #[must_use]
    pub const fn source(&self) -> &CanonicalRecordHeader<'source> {
        &self.source
    }

    /// Borrows each statistic in its original physical slot.
    #[must_use]
    pub const fn actor_stats(&self) -> &SourcedValue<Vec<SourcedValue<ActorStat<'source>>>> {
        &self.actor_stats
    }

    /// Borrows the original members outside the actor statistics.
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
        let actor_stats = fields.class_array_to(STATS, "ActorStatData", notes, ActorStat::read)?;
        let state = authored_fields::complete_array_state(&actor_stats);
        let additional_fields = fields.authored_members_except([(STATS, state)])?;
        Ok(Self {
            source,
            actor_stats,
            additional_fields,
        })
    }
}

/// One named statistic and its original status setup.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct ActorStat<'source> {
    /// Original type and remaining statistic members.
    #[serde(flatten)]
    pub source: UnitSource<'source>,
    /// Original statistic label.
    pub stat_type: SourcedValue<&'source str>,
    /// Owned effect configuration or preset selector.
    pub effect_setup: SourcedValue<ActorEffectSetup<'source>>,
}

impl<'source> ActorStat<'source> {
    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let stat_type = fields.borrowed_enum_to(STAT_TYPE, "ActorStatType", notes)?;
        let effect_setup = fields.strong_pointer_family_to(
            SETUP,
            "StatusEffectSetupBase",
            notes,
            ActorEffectSetup::read,
        )?;
        let source = UnitSource::read(
            fields,
            [
                (STAT_TYPE, stat_type.state()),
                (SETUP, effect_setup.state()),
            ],
        )?;
        Ok(Self {
            source,
            stat_type,
            effect_setup,
        })
    }
}

/// One concrete setup with the statuses it owns directly.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct ActorEffectSetup<'source> {
    /// Concrete type and any unexpanded preset reference.
    #[serde(flatten)]
    pub source: UnitSource<'source>,
    /// Original slots, absent on a preset selector.
    pub actor_statuses: SourcedValue<Vec<SourcedValue<ActorStatus<'source>>>>,
}

impl<'source> ActorEffectSetup<'source> {
    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let actor_statuses = fields.strong_pointer_family_array_to(
            STATUSES,
            "ActorStatusData",
            notes,
            ActorStatus::read,
        )?;
        let state = authored_fields::complete_array_state(&actor_statuses);
        let source = UnitSource::read(fields, [(STATUSES, state)])?;
        Ok(Self {
            source,
            actor_statuses,
        })
    }
}

/// One named status and the effect triggers attached to it.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct ActorStatus<'source> {
    /// Original type and remaining status members.
    #[serde(flatten)]
    pub source: UnitSource<'source>,
    /// Original status label.
    pub actor_status_type: SourcedValue<&'source str>,
    /// Trigger slots including null pointers.
    pub status_effect_triggers: SourcedValue<Vec<SourcedValue<ActorEffectTrigger<'source>>>>,
}

impl<'source> ActorStatus<'source> {
    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let actor_status_type = fields.borrowed_enum_to(STATUS_TYPE, "ActorStatusType", notes)?;
        let status_effect_triggers = fields.strong_pointer_family_array_to(
            TRIGGERS,
            "StatusEffectTrigger",
            notes,
            ActorEffectTrigger::read,
        )?;
        let state = authored_fields::complete_array_state(&status_effect_triggers);
        let source = UnitSource::read(
            fields,
            [(STATUS_TYPE, actor_status_type.state()), (TRIGGERS, state)],
        )?;
        Ok(Self {
            source,
            actor_status_type,
            status_effect_triggers,
        })
    }
}

/// An effect declaration with its trigger interval and original value.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct ActorEffectTrigger<'source> {
    /// Concrete trigger type and remaining members.
    #[serde(flatten)]
    pub source: UnitSource<'source>,
    /// Original effect label.
    pub status_effect_type: SourcedValue<&'source str>,
    /// Lower bound of the trigger interval.
    pub trigger_min_threshold: SourcedValue<ResourceFloat32>,
    /// Upper bound of the trigger interval.
    pub trigger_max_threshold: SourcedValue<ResourceFloat32>,
    /// Effect value in the original pointer family.
    pub value: SourcedValue<ActorEffectValue<'source>>,
}

impl<'source> ActorEffectTrigger<'source> {
    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let status_effect_type = fields.borrowed_enum_to(EFFECT_TYPE, "StatusEffectType", notes)?;
        let trigger_min_threshold = fields.single(MIN_THRESHOLD, notes)?;
        let trigger_max_threshold = fields.single(MAX_THRESHOLD, notes)?;
        let value = fields.strong_pointer_family_to(
            VALUE,
            "StatusEffectValue",
            notes,
            ActorEffectValue::read,
        )?;
        let source = UnitSource::read(
            fields,
            [
                (EFFECT_TYPE, status_effect_type.state()),
                (MIN_THRESHOLD, trigger_min_threshold.state()),
                (MAX_THRESHOLD, trigger_max_threshold.state()),
                (VALUE, value.state()),
            ],
        )?;
        Ok(Self {
            source,
            status_effect_type,
            trigger_min_threshold,
            trigger_max_threshold,
            value,
        })
    }
}

/// Authored damage coefficients when supplied by the concrete effect value.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct ActorEffectValue<'source> {
    /// Concrete value type and any members outside the damage curve.
    #[serde(flatten)]
    pub source: UnitSource<'source>,
    /// Base damage coefficient.
    pub base_damage: SourcedValue<ResourceFloat32>,
    /// Minimum damage coefficient.
    pub min_damage: SourcedValue<ResourceFloat32>,
    /// Original falloff coefficient.
    pub damage_falloff: SourcedValue<ResourceFloat32>,
}

impl<'source> ActorEffectValue<'source> {
    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        const BASE: &str = "baseDamage";
        const MINIMUM: &str = "minDamage";
        const FALLOFF: &str = "damageFalloff";
        let base_damage = fields.single(BASE, notes)?;
        let min_damage = fields.single(MINIMUM, notes)?;
        let damage_falloff = fields.single(FALLOFF, notes)?;
        let source = UnitSource::read(
            fields,
            [
                (BASE, base_damage.state()),
                (MINIMUM, min_damage.state()),
                (FALLOFF, damage_falloff.state()),
            ],
        )?;
        Ok(Self {
            source,
            base_damage,
            min_damage,
            damage_falloff,
        })
    }
}
