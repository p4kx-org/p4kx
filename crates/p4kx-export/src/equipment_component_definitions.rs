// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, Build, CancelToken, DataForgeEntry, EvidenceStatus, Language, LocalizationNote,
};

use super::{EquipmentDependencyCoverage, EquipmentSnapshot};
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    ParsedCatalogQueries, ValueSelection,
};
use crate::catalog_text_contract::{CanonicalText, GameTextRef, PublicNameRef};
use crate::catalog_v3::component_definition_sources::{
    ArmorMacros, ConsumableSubtypes, ConsumableTypes, GlobalJumpConfigurations,
    JumpDriveFlightTuning, JumpTunnelForces, MiningLaserGlobals, SharedRadarParams,
    TurretModifiers,
};

pub use crate::catalog_v3::catalog_independent_configurations::{
    AuthoredList as ConsumableList, ConsumableEffect, ConsumableSubtype, ConsumableType,
    DamageResistanceMacro, DurabilityResistanceEntry,
    EffectParameters as ConsumableEffectParameters, GasMass as ConsumableGasMass,
    GlobalJumpConfiguration, MacroBody as DamageResistanceMacroBody, MiningLaserGlobalDefinition,
    OrderedCurve, Override as ConsumableBuffOverride, RadarSystemSharedParams, ResistanceSet, Rtpc,
    TurretHealthModifier,
};

pub use crate::catalog_v3::component_definition_sources::JumpDriveDefinition;

#[path = "equipment_component_definition_read.rs"]
mod read;
use read::Query;

/// Selected physical definitions and their local texts without source assessment.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct DefinitionValues<'source, Row> {
    /// Build of the Archive.
    pub build: Option<Build>,
    /// Presence of the definition family in the schema.
    pub availability: DatasetAvailability,
    /// Matching definitions in physical selection order.
    pub rows: Vec<Row>,
    /// Public names reached by the selected definitions.
    pub public_names: Vec<CanonicalText<'source, PublicNameRef>>,
    /// Game texts reached by the selected definitions.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Requested languages for a localized family.
    pub requested_languages: Vec<Language>,
    /// Selected languages with available files.
    pub available_languages: Vec<Language>,
    /// Problems encountered reading the selected translations.
    pub localization_notes: Vec<LocalizationNote>,
    /// Physical selection failures, independent of dependency coverage.
    pub selection: ValueSelection,
    /// Source and dependency checks skipped for this query.
    pub evidence: EvidenceStatus,
}

/// Selected definition Records, canonical source cells and discovery coverage.
pub type ComponentDefinitionSnapshot<'source, Row> =
    EquipmentSnapshot<'source, Row, EquipmentDependencyCoverage>;

impl<Row> ComponentDefinitionSnapshot<'_, Row> {
    /// Borrows the source coverage of required definition-family discovery.
    #[must_use]
    pub const fn definition_discovery(&self) -> &EquipmentDependencyCoverage {
        &self.dependency_coverage
    }
}

macro_rules! definition_query {
    ($family:ty, $row:ident, $snapshot:ident, $with:ident, $from:ident, $policy:expr; $($language:ident)?) => {
        /// Selected canonical rows and original source evidence for this definition family.
        pub type $snapshot<'source> = ComponentDefinitionSnapshot<'source, $row<'source>>;

        /// Reads selected physical definitions from the Archive's DataForge.
        ///
        /// # Errors
        /// Returns source evidence, Archive change or cancellation errors.
        pub fn $with<T>(
            archive: &Archive,
            selection: CatalogRecordSelection,
            $($language: CatalogLanguageSelection<'_>,)?
            cancel: Option<&CancelToken>,
            inspect: impl FnOnce($snapshot<'_>) -> T,
        ) -> Result<T, CatalogError> {
            CatalogQuerySession::open(archive, $policy, cancel)?.$with(selection, cancel, inspect)
        }

        /// Reads selected definitions using the Archive's already decoded DataForge.
        ///
        /// # Errors
        /// Returns query errors or a source-origin mismatch for a foreign Entry.
        pub fn $from<T>(
            archive: &Archive,
            entry: &DataForgeEntry,
            selection: CatalogRecordSelection,
            $($language: CatalogLanguageSelection<'_>,)?
            cancel: Option<&CancelToken>,
            inspect: impl FnOnce($snapshot<'_>) -> T,
        ) -> Result<T, CatalogError> {
            CatalogQuerySession::from_entry(archive, entry, $policy, cancel)?
                .$with(selection, cancel, inspect)
        }

        impl CatalogQuerySession<'_> {
            /// Reads selected definitions through this Archive session.
            ///
            /// # Errors
            /// Returns query errors, Archive change or cancellation.
            pub fn $with<T>(
                &self,
                selection: CatalogRecordSelection,
                cancel: Option<&CancelToken>,
                inspect: impl FnOnce($snapshot<'_>) -> T,
            ) -> Result<T, CatalogError> {
                self.parsed(cancel)?.$with(selection, cancel, inspect)
            }
        }

        impl $crate::catalog_queries::ValuesOnly<'_, '_> {
            /// Supplies typed definition values without field or dependency assessments.
            /// Missing targets do not certify absence.
            ///
            /// # Errors
            /// Returns input, Archive-change or cancellation errors.
            pub fn $with<T>(
                &self,
                selection: CatalogRecordSelection,
                cancel: Option<&CancelToken>,
                inspect: impl FnOnce(
                    $crate::catalog_queries::equipment::component_definitions::DefinitionValues<
                        '_, $row<'_>,
                    >,
                ) -> T,
            ) -> Result<T, CatalogError> {
                self.parsed.project(cancel, |archive, entry, forge| {
                    Query { archive, entry, forge, selection, languages: self.parsed.languages(), cancel }
                        .values::<$family, T>(inspect)
                })
            }
        }

        impl ParsedCatalogQueries<'_> {
            /// Reads selected definitions through this parsed DataForge view.
            ///
            /// # Errors
            /// Returns query errors, Archive change or cancellation.
            pub fn $with<T>(
                &self,
                selection: CatalogRecordSelection,
                cancel: Option<&CancelToken>,
                inspect: impl FnOnce($snapshot<'_>) -> T,
            ) -> Result<T, CatalogError> {
                self.project(cancel, |archive, entry, forge| {
                    Query { archive, entry, forge, selection, languages: self.languages(), cancel }
                        .read::<$family, T>(inspect)
                })
            }
        }
    };
}

definition_query!(
    JumpDriveFlightTuning, JumpDriveDefinition, JumpDriveFlightTuningSnapshot,
    with_jump_drive_flight_tuning, with_jump_drive_flight_tuning_from,
    CatalogLanguageSelection::Selected(&[]);
);
definition_query!(
    JumpTunnelForces, JumpDriveDefinition, JumpTunnelForceSnapshot,
    with_jump_tunnel_forces, with_jump_tunnel_forces_from,
    CatalogLanguageSelection::Selected(&[]);
);
definition_query!(
    GlobalJumpConfigurations, GlobalJumpConfiguration, GlobalJumpConfigurationSnapshot,
    with_global_jump_point_configurations, with_global_jump_point_configurations_from,
    CatalogLanguageSelection::Selected(&[]);
);
definition_query!(
    ArmorMacros, DamageResistanceMacro, DamageResistanceMacroSnapshot, with_damage_resistance_macros,
    with_damage_resistance_macros_from, CatalogLanguageSelection::Selected(&[]);
);
definition_query!(
    SharedRadarParams, RadarSystemSharedParams, RadarSystemSharedParamsSnapshot,
    with_radar_system_shared_params, with_radar_system_shared_params_from,
    CatalogLanguageSelection::Selected(&[]);
);
definition_query!(
    MiningLaserGlobals, MiningLaserGlobalDefinition, MiningLaserGlobalSnapshot, with_mining_laser_globals,
    with_mining_laser_globals_from, CatalogLanguageSelection::Selected(&[]);
);
definition_query!(
    TurretModifiers, TurretHealthModifier, TurretHealthModifierSnapshot, with_turret_health_modifiers,
    with_turret_health_modifiers_from, CatalogLanguageSelection::Selected(&[]);
);
definition_query!(
    ConsumableTypes, ConsumableType, ConsumableTypeSnapshot, with_consumable_types,
    with_consumable_types_from, CatalogLanguageSelection::Selected(&[]);
);
definition_query!(
    ConsumableSubtypes, ConsumableSubtype, ConsumableSubtypeSnapshot, with_consumable_subtypes,
    with_consumable_subtypes_from, languages; languages
);

/// Selective reads of actor environment and user interface configuration.
#[path = "environment_query.rs"]
pub mod environment;
#[path = "interaction_condition_query.rs"]
pub(super) mod interaction_conditions;

/// Selective reads of cockpit display lists and views.
#[path = "display_query.rs"]
pub mod displays;
#[path = "equipment_game_mode_query.rs"]
pub(in crate::build::catalog_queries) mod game_modes;
#[path = "weather_query.rs"]
pub(in crate::build::catalog_queries) mod weather;
