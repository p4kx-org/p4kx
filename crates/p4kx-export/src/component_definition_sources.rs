// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, DataForge, RecordTree};

use super::catalog_independent_configurations::actor_environment::{
    self, ActorForceReactions, ActorMovementModifiers, ActorStatusEffects,
};
use super::catalog_independent_configurations::canvas_bindings::CanvasBindings;
use super::catalog_independent_configurations::canvas_styles::style_rules;
use super::catalog_independent_configurations::canvas_styles::ui_styles::{
    self, UiExternalColor, UiStyle,
};
use super::catalog_independent_configurations::canvas_styles::{self, CanvasStyles};
use super::catalog_independent_configurations::cockpit_displays::{self, DisplayViewList};
use super::catalog_independent_configurations::electrical_behavior::{
    ElectricalBehavior, SOURCE_TYPE as ELECTRICAL_BEHAVIOR,
};
use super::catalog_independent_configurations::item_radar::SHARED_RADAR_PARAMS;
use super::catalog_independent_configurations::{
    CONSUMABLE_SUBTYPE, CONSUMABLE_TYPE, ConsumableSubtype, ConsumableType,
    DAMAGE_RESISTANCE_MACRO, DamageResistanceMacro, GLOBAL_JUMP_TYPES, GlobalJumpConfiguration,
    HEALTH_MODIFIER, MINING_LASER_GLOBAL, MiningLaserGlobalDefinition, RadarSystemSharedParams,
    TurretHealthModifier, observe_modifier_types,
};
use super::catalog_jump_drive::{FLIGHT_PARAMS, TUNNEL_FORCES};
use super::interaction_conditions::presets::{self, InteractionConditionPreset};
pub use super::jump_drive_definitions::JumpDriveDefinition;
use super::referenced_definition_read;
use crate::CatalogError;
use crate::catalog_projection::{CatalogProjection, TextOwner};
use crate::catalog_queries::CatalogRecordSelection;
use crate::catalog_read::scoped_source_read::ScopedSourceRead;
use crate::export_field_inspection::ConfigurationInspection;
use crate::export_ledger::ExportLedger;
use crate::record_observation::RecordObservation;

#[path = "arena_loadouts.rs"]
pub(crate) mod arena_loadouts;

pub(crate) trait Definition {
    type Row<'source>;
    const SOURCE_TYPES: &'static [&'static str];
    const TEXT_OWNER: Option<TextOwner> = None;

    fn observe_types<'source>(
        _forge: &'source DataForge<'source>,
        _projection: &CatalogProjection<'_, 'source>,
        _selection: CatalogRecordSelection,
        _cancel: Option<&CancelToken>,
    ) -> Result<(Vec<&'source str>, ExportLedger), CatalogError> {
        Ok((Self::SOURCE_TYPES.to_vec(), ExportLedger::default()))
    }

    fn project<'source>(
        tree: &RecordTree<'source>,
        projection: &CatalogProjection<'_, 'source>,
        admission: &RecordObservation<'_, 'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<ScopedSourceRead<Self::Row<'source>>, CatalogError>;
}

macro_rules! direct_definition {
    ($marker:ident, $row:ident, $source:expr, $inspection:ident) => {
        pub(crate) struct $marker;

        impl Definition for $marker {
            type Row<'source> = $row<'source>;
            const SOURCE_TYPES: &'static [&'static str] = $source;

            fn project<'source>(
                tree: &RecordTree<'source>,
                projection: &CatalogProjection<'_, 'source>,
                admission: &RecordObservation<'_, 'source>,
                cancel: Option<&CancelToken>,
            ) -> Result<ScopedSourceRead<Self::Row<'source>>, CatalogError> {
                referenced_definition_read::read_selected(
                    tree,
                    projection.original(),
                    admission,
                    ConfigurationInspection::$inspection,
                    cancel,
                    $row::read,
                )
            }
        }
    };
}

direct_definition!(
    ActorForceReactionsRecords,
    ActorForceReactions,
    &[actor_environment::FORCE_REACTIONS],
    ActorForceReactions
);
direct_definition!(
    ActorMovementModifiersRecords,
    ActorMovementModifiers,
    &[actor_environment::MOVEMENT_MODIFIERS],
    ActorMovementModifiers
);
direct_definition!(
    ActorStatusEffectsRecords,
    ActorStatusEffects,
    &[actor_environment::STATUS_EFFECTS],
    ActorStatusEffects
);
direct_definition!(
    CanvasBindingRecords,
    CanvasBindings,
    &[canvas_styles::SOURCE_TYPE],
    CanvasBindings
);
direct_definition!(
    InteractionConditionPresetRecords,
    InteractionConditionPreset,
    &[presets::SOURCE_TYPE],
    InteractionConditionPreset
);
direct_definition!(
    DisplayViewLists,
    DisplayViewList,
    &[cockpit_displays::LIST],
    DisplayViewLists
);
direct_definition!(UiStyleRecords, UiStyle, &[style_rules::STYLE], UiStyles);
direct_definition!(
    UiExternalColorRecords,
    UiExternalColor,
    &[ui_styles::EXTERNAL],
    UiExternalColors
);
direct_definition!(
    CanvasStyleRecords,
    CanvasStyles,
    &[canvas_styles::SOURCE_TYPE],
    CanvasStyles
);
direct_definition!(
    ElectricalBehaviors,
    ElectricalBehavior,
    &[ELECTRICAL_BEHAVIOR],
    ElectricalBehavior
);
direct_definition!(
    JumpDriveFlightTuning,
    JumpDriveDefinition,
    &[FLIGHT_PARAMS],
    JumpDriveDefinition
);
direct_definition!(
    ArmorMacros,
    DamageResistanceMacro,
    &[DAMAGE_RESISTANCE_MACRO],
    DamageResistanceMacro
);
direct_definition!(
    SharedRadarParams,
    RadarSystemSharedParams,
    &[SHARED_RADAR_PARAMS],
    RadarSystemSharedParams
);
direct_definition!(
    MiningLaserGlobals,
    MiningLaserGlobalDefinition,
    &[MINING_LASER_GLOBAL],
    MiningLaserGlobal
);
direct_definition!(
    ConsumableTypes,
    ConsumableType,
    &[CONSUMABLE_TYPE],
    ConsumableDefinition
);

direct_definition!(
    JumpTunnelForces,
    JumpDriveDefinition,
    &[TUNNEL_FORCES],
    JumpDriveDefinition
);
direct_definition!(
    GlobalJumpConfigurations,
    GlobalJumpConfiguration,
    GLOBAL_JUMP_TYPES,
    JumpPointGlobal
);

pub(crate) struct ConsumableSubtypes;

impl Definition for ConsumableSubtypes {
    type Row<'source> = ConsumableSubtype<'source>;
    const SOURCE_TYPES: &'static [&'static str] = &[CONSUMABLE_SUBTYPE];
    const TEXT_OWNER: Option<TextOwner> = Some(TextOwner::ConsumableSubtypes);

    fn project<'source>(
        tree: &RecordTree<'source>,
        projection: &CatalogProjection<'_, 'source>,
        admission: &RecordObservation<'_, 'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<ScopedSourceRead<Self::Row<'source>>, CatalogError> {
        referenced_definition_read::read_selected(
            tree,
            projection.original(),
            admission,
            ConfigurationInspection::ConsumableDefinition,
            cancel,
            |_, header, fields, notes| ConsumableSubtype::read(header, fields, projection, notes),
        )
    }
}

pub(crate) struct TurretModifiers;

impl Definition for TurretModifiers {
    type Row<'source> = TurretHealthModifier<'source>;
    const SOURCE_TYPES: &'static [&'static str] = &[HEALTH_MODIFIER];

    fn observe_types<'source>(
        forge: &'source DataForge<'source>,
        projection: &CatalogProjection<'_, 'source>,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
    ) -> Result<(Vec<&'source str>, ExportLedger), CatalogError> {
        if !matches!(selection, CatalogRecordSelection::All) {
            let mut needs_discovery = false;
            selection.for_each(forge, cancel, |record| {
                needs_discovery |= record.type_name().is_ok_and(|name| name != HEALTH_MODIFIER);
                Ok(())
            })?;
            if !needs_discovery {
                return Ok((vec![HEALTH_MODIFIER], ExportLedger::default()));
            }
        }
        observe_modifier_types(forge, projection.original(), cancel)
    }

    fn project<'source>(
        tree: &RecordTree<'source>,
        projection: &CatalogProjection<'_, 'source>,
        admission: &RecordObservation<'_, 'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<ScopedSourceRead<Self::Row<'source>>, CatalogError> {
        referenced_definition_read::read_selected(
            tree,
            projection.original(),
            admission,
            ConfigurationInspection::TurretHealthModifier,
            cancel,
            TurretHealthModifier::read,
        )
    }
}
