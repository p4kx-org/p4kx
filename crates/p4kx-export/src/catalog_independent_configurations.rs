// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_extraction::DataForge;
use schemars::JsonSchema;
use serde::Serialize;

use super::catalog_entity_component_read::ComponentKind;
use super::catalog_mission_board::{KIND as MISSION_BOARDS, MissionBoard};
use super::catalog_radar_options::RadarOptionsConfiguration;
use super::catalog_resource_network_configuration::ResourceNetworkConfiguration;
use super::catalog_resource_network_read::{self, GameModeRead};
use super::component_sources::physical_component;
use super::interaction_conditions::presets::InteractionConditionPreset;
use super::jump_drive_definitions::{self, JumpDriveDefinitions};
use super::location_inventory_definition::LocationInventory;
use super::referenced_definition_read::Definitions;
use super::weapon_action_recoil_definitions::{self, WeaponActionRecoilDefinition};
use super::weapon_procedural_definitions::{self, WeaponProceduralTables};
use crate::catalog_number_capture::CapturedNumber;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_table::CatalogTable;
use crate::collected::Collected;
use crate::contract_recovery::{ItemRecoveryEconomy, ItemRecoveryOverrides};
use crate::export_field_inspection::ConfigurationInspection;
use crate::recovery::{self, ItemRecoveryPolicy, Recovery};
use crate::schema_fields::every_field_required;
use crate::{CatalogError, CatalogOptions};
use entity_animation_controller::{EntityAnimationController, KIND as ANIMATION_CONTROLLERS};
use loot_generation_component::{KIND as LOOT_GENERATION, LootGenerationComponent};

#[path = "actor_environment.rs"]
pub(crate) mod actor_environment;
#[path = "canvas_bindings.rs"]
pub(crate) mod canvas_bindings;
#[path = "canvas_styles.rs"]
pub(crate) mod canvas_styles;
#[path = "cockpit_displays.rs"]
pub(crate) mod cockpit_displays;
#[path = "independent_component_table.rs"]
mod component_table;
#[path = "consumable_tables.rs"]
pub(crate) mod consumables;
#[path = "electrical_behavior.rs"]
pub(crate) mod electrical_behavior;
#[path = "catalog_entity_animation_controller.rs"]
pub(crate) mod entity_animation_controller;
#[path = "flight_configuration_tables.rs"]
pub(in crate::catalog_v3) mod flight_configuration_tables;
#[path = "hackable_configuration.rs"]
pub(crate) mod hackable_configuration;
#[path = "item_linked_definitions.rs"]
mod item_linked_definitions;
#[path = "catalog_item_radar.rs"]
pub(crate) mod item_radar;
#[path = "catalog_jump_point.rs"]
mod jump_point;
#[path = "jump_point_globals.rs"]
mod jump_point_globals;
#[path = "loot_generation_component.rs"]
pub(crate) mod loot_generation_component;
#[path = "mining_configuration_tables.rs"]
pub(crate) mod mining_configurations;
#[path = "catalog_ordered_curve.rs"]
pub(super) mod ordered_curve;
#[path = "turret_health.rs"]
pub(crate) mod turret_health;
#[path = "ui_configuration_tables.rs"]
mod ui_configuration_tables;
#[path = "ui_owner.rs"]
pub(crate) mod ui_owner;
#[path = "water_interactions.rs"]
pub(crate) mod water;
#[path = "worn_gear_tables.rs"]
pub(crate) mod worn_gear;
use consumables::{ConsumableConfigurations, ConsumableTables};
pub(crate) use consumables::{
    ConsumableDefinitions, SUBTYPE as CONSUMABLE_SUBTYPE, TYPE as CONSUMABLE_TYPE,
};
pub use consumables::{ConsumableSubtype, ConsumableType};

pub use super::authored_effect_resource::Rtpc;
pub use super::catalog_durability::resistance::{DurabilityResistanceEntry, ResistanceSet};
pub use consumables::{AuthoredList, ConsumableEffect, EffectParameters, GasMass, Override};
use electrical_behavior::ElectricalBehavior;
use flight_configuration_tables::FlightConfigurationTables;
use hackable_configuration::{HackableConfiguration, KIND as HACKABLE_DEVICES};
pub(crate) use item_linked_definitions::ItemLinkedDefinitions;
pub use item_radar::RadarSystemSharedParams;
pub use jump_point::JumpPointConfiguration;
pub use jump_point_globals::GlobalJumpConfiguration;
pub(crate) use jump_point_globals::SOURCE_TYPES as GLOBAL_JUMP_TYPES;
pub(crate) use mining_configurations::GLOBAL as MINING_LASER_GLOBAL;
use mining_configurations::MiningConfigurationTables;
pub use mining_configurations::MiningLaserGlobalDefinition;
pub use ordered_curve::OrderedCurve;
pub use turret_health::TurretHealthModifier;
pub(crate) use turret_health::{HEALTH_MODIFIER, observe_modifier_types};
use turret_health::{TurretHealth, TurretTables};
pub(crate) use worn_gear::MACRO as DAMAGE_RESISTANCE_MACRO;
use worn_gear::WornGearTables;
pub use worn_gear::{DamageResistanceMacro, MacroBody};

/// Independently scoped configurations with their physical owners.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub(crate) struct IndependentConfigurationTables<'source> {
    item_recovery_economy: CatalogTable<ItemRecoveryEconomy<'source>>,
    item_recovery_overrides: CatalogTable<ItemRecoveryOverrides>,
    item_recovery_policy: CatalogTable<ItemRecoveryPolicy<'source>>,
    resource_network_parameters: CatalogTable<ResourceNetworkConfiguration<'source>>,
    radar_options: CatalogTable<RadarOptionsConfiguration<'source>>,
    electrical_behaviors: CatalogTable<ElectricalBehavior<'source>>,
    #[serde(flatten)]
    ui: ui_configuration_tables::UiTables<'source>,
    interaction_condition_presets: CatalogTable<InteractionConditionPreset<'source>>,
    #[serde(flatten)]
    water: water::WaterTables<'source>,
    #[serde(flatten)]
    actor_environment: actor_environment::ActorEnvironmentTables<'source>,
    mission_boards: CatalogTable<MissionBoard<'source>>,
    entity_animation_controllers: CatalogTable<EntityAnimationController<'source>>,
    loot_generation: CatalogTable<LootGenerationComponent<'source>>,
    hackable_devices: CatalogTable<HackableConfiguration<'source>>,
    turret_health: CatalogTable<TurretHealth<'source>>,
    #[serde(flatten)]
    pub(crate) flight: FlightConfigurationTables<'source>,
    #[serde(flatten)]
    jump_drive_definitions: JumpDriveDefinitions<'source>,
    jump_point_configurations: CatalogTable<JumpPointConfiguration<'source>>,
    global_jump_point_configurations: CatalogTable<GlobalJumpConfiguration<'source>>,
    #[serde(flatten)]
    worn_gear: WornGearTables<'source>,
    item_radars: CatalogTable<item_radar::ItemRadar<'source>>,
    #[serde(flatten)]
    consumables: ConsumableConfigurations<'source>,
    #[serde(flatten)]
    mining_configurations: MiningConfigurationTables<'source>,
}

pub(crate) struct IndependentConfigurations<'source> {
    pub(crate) location_inventories: CatalogTable<LocationInventory<'source>>,
    pub(crate) tables: IndependentConfigurationTables<'source>,
    pub(crate) weapon_action_recoil_definitions:
        CatalogTable<WeaponActionRecoilDefinition<'source>>,
    pub(crate) weapon_procedural: WeaponProceduralTables<'source>,
    pub(crate) item_linked_definitions: ItemLinkedDefinitions<'source>,
    pub(crate) turret_health_modifiers: CatalogTable<TurretHealthModifier<'source>>,
    pub(crate) consumable_definitions: ConsumableDefinitions<'source>,
    pub(crate) mining_laser_globals: CatalogTable<MiningLaserGlobalDefinition<'source>>,
    pub(crate) recovery_numbers: Vec<CapturedNumber>,
    pub(crate) configuration_numbers: Vec<CapturedNumber>,
}

/// Collects source evidence and output rows for the global configuration tables.
pub(crate) fn read<'source>(
    forge: &'source DataForge<'source>,
    projection: &CatalogProjection<'_, 'source>,
    options: &CatalogOptions<'_>,
    collected: &mut Collected<'source>,
    jump_owners: &HashSet<u32>,
) -> Result<IndependentConfigurations<'source>, CatalogError> {
    let (recovery, recovery_numbers) = read_recovery(forge, projection, options, collected)?;
    let (game_mode, mut numbers) = read_game_mode(forge, projection, options, collected)?;
    let mut components =
        PhysicalComponents::new(forge, projection, options, collected, &mut numbers);
    let electrical_behaviors = components.electrical_behaviors()?;
    let jump_drive_definitions = components.jump_definitions()?;
    let flight = FlightConfigurationTables::read(&mut components)?;
    let weapon_action_recoil_definitions = components.weapon_recoil()?;
    let weapon_procedural = components.weapon_procedural()?;
    let mission_boards = components.table(MISSION_BOARDS, MissionBoard::read)?;
    components.gateway_panels()?;
    let entity_animation_controllers =
        components.table(ANIMATION_CONTROLLERS, EntityAnimationController::read)?;
    let loot_generation = components.table(LOOT_GENERATION, LootGenerationComponent::read)?;
    let hackable_devices = components.table(HACKABLE_DEVICES, HackableConfiguration::read)?;
    let jump_points = components.jump_points(jump_owners)?;
    let turret = TurretTables::read(&mut components)?;
    let worn_gear = WornGearTables::read(&mut components)?;
    let (item_radars, item_linked_definitions) =
        item_linked_definitions::read_for_items(&mut components, &worn_gear)?;
    let consumables = ConsumableTables::read(&mut components)?;
    let mining_configurations = MiningConfigurationTables::read(&mut components)?;
    let mining_laser_globals = mining_configurations.globals(&mut components)?;
    Ok(IndependentConfigurations {
        location_inventories: components.location_inventories()?,
        tables: IndependentConfigurationTables {
            item_recovery_economy: recovery.economy,
            item_recovery_overrides: recovery.overrides,
            item_recovery_policy: recovery.policy,
            resource_network_parameters: game_mode.resource_network_parameters,
            radar_options: game_mode.radar_options,
            electrical_behaviors,
            ui: ui_configuration_tables::UiTables::read(&mut components)?,
            interaction_condition_presets: components.interaction_condition_presets()?,
            water: water::WaterTables::read(&mut components)?,
            actor_environment: actor_environment::ActorEnvironmentTables::read(&mut components)?,
            mission_boards,
            entity_animation_controllers,
            loot_generation,
            hackable_devices,
            turret_health: turret.health,
            flight,
            jump_drive_definitions,
            jump_point_configurations: jump_points.local,
            global_jump_point_configurations: jump_points.global,
            worn_gear,
            item_radars,
            consumables: consumables.configurations,
            mining_configurations,
        },
        weapon_action_recoil_definitions,
        item_linked_definitions,
        turret_health_modifiers: turret.modifiers,
        consumable_definitions: consumables.definitions,
        mining_laser_globals,
        weapon_procedural,
        recovery_numbers,
        configuration_numbers: numbers,
    })
}

struct RecoveryTables<'source> {
    economy: CatalogTable<ItemRecoveryEconomy<'source>>,
    overrides: CatalogTable<ItemRecoveryOverrides>,
    policy: CatalogTable<ItemRecoveryPolicy<'source>>,
}

fn read_recovery<'source>(
    forge: &'source DataForge<'source>,
    projection: &CatalogProjection<'_, 'source>,
    options: &CatalogOptions<'_>,
    collected: &mut Collected<'source>,
) -> Result<(RecoveryTables<'source>, Vec<CapturedNumber>), CatalogError> {
    let Recovery {
        economy,
        overrides,
        policy,
        numbers,
        failures,
        ledger,
    } = recovery::read_recovery(forge, projection, options.filter, options.cancel)?;
    collected.ledger.merge(ledger);
    collected.add_failures(failures);
    Ok((
        RecoveryTables {
            economy,
            overrides,
            policy,
        },
        numbers,
    ))
}

struct GameModeTables<'source> {
    resource_network_parameters: CatalogTable<ResourceNetworkConfiguration<'source>>,
    radar_options: CatalogTable<RadarOptionsConfiguration<'source>>,
}

struct JumpPointTables<'source> {
    local: CatalogTable<JumpPointConfiguration<'source>>,
    global: CatalogTable<GlobalJumpConfiguration<'source>>,
}

fn read_game_mode<'source>(
    forge: &'source DataForge<'source>,
    projection: &CatalogProjection<'_, 'source>,
    options: &CatalogOptions<'_>,
    collected: &mut Collected<'source>,
) -> Result<(GameModeTables<'source>, Vec<CapturedNumber>), CatalogError> {
    let GameModeRead {
        resource_network_parameters,
        radar_options,
        numbers,
        failures,
        ledger,
    } = catalog_resource_network_read::read(
        forge,
        projection.original(),
        options.filter,
        options.cancel,
    )?;
    collected.ledger.merge(ledger);
    collected.add_failures(failures);
    Ok((
        GameModeTables {
            resource_network_parameters,
            radar_options,
        },
        numbers,
    ))
}

const JUMP_POINTS: ComponentKind = ComponentKind {
    source_type: jump_point::COMPONENT,
    inspection: ConfigurationInspection::JumpPoint,
};
physical_component!(JumpPointComponents, JumpPointConfiguration, JUMP_POINTS);

struct PhysicalComponents<'options, 'input, 'source> {
    forge: &'source DataForge<'source>,
    projection: &'options CatalogProjection<'input, 'source>,
    options: &'options CatalogOptions<'input>,
    collected: &'options mut Collected<'source>,
    numbers: &'options mut Vec<CapturedNumber>,
}

impl<'source> PhysicalComponents<'_, '_, 'source> {
    fn keep_definitions<Row>(&mut self, definitions: Definitions<'source, Row>) -> Vec<Row> {
        self.numbers.extend(definitions.numbers);
        self.collected.ledger.merge(definitions.ledger);
        self.collected.add_failures(definitions.failures);
        definitions.rows.into_iter().map(|(_, row)| row).collect()
    }

    fn gateway_panels(&mut self) -> Result<(), CatalogError> {
        let panels = self.table(
            ComponentKind {
                source_type: super::catalog_facility::TRANSPORT_PANEL,
                inspection: ConfigurationInspection::TransportGatewayPanel,
            },
            super::catalog_facility::Facility::gateway,
        )?;
        self.collected
            .entity_configurations
            .add_gateway_panels(panels.rows);
        Ok(())
    }

    fn jump_points(
        &mut self,
        owners: &HashSet<u32>,
    ) -> Result<JumpPointTables<'source>, CatalogError> {
        let local = self.selected_table(JUMP_POINTS, JumpPointConfiguration::read, Some(owners))?;
        let global = jump_point_globals::read(
            self.forge,
            self.projection.original(),
            self.options.filter,
            self.options.cancel,
        )?;
        self.numbers.extend(global.numbers);
        self.collected.ledger.merge(global.ledger);
        self.collected.add_failures(global.failures);
        Ok(JumpPointTables {
            local,
            global: jump_point_globals::table(self.forge, global.rows),
        })
    }

    fn jump_definitions(&mut self) -> Result<JumpDriveDefinitions<'source>, CatalogError> {
        let jump = jump_drive_definitions::read(
            self.forge,
            self.projection.original(),
            self.options.filter,
            self.options.cancel,
            &self.collected.item_components.jump_drives,
        )?;
        self.numbers.extend(jump.numbers);
        self.collected.ledger.merge(jump.ledger);
        self.collected.add_failures(jump.failures);
        Ok(jump.tables)
    }

    fn weapon_recoil(
        &mut self,
    ) -> Result<CatalogTable<WeaponActionRecoilDefinition<'source>>, CatalogError> {
        let recoil = weapon_action_recoil_definitions::read(
            self.forge,
            self.projection.original(),
            self.options.filter,
            self.options.cancel,
            &self.collected.item_components.weapon_actions,
        )?;
        self.numbers.extend(recoil.numbers);
        self.collected.ledger.merge(recoil.ledger);
        self.collected.add_failures(recoil.failures);
        Ok(weapon_action_recoil_definitions::table(
            self.forge,
            recoil.rows.into_iter().map(|(_, row)| row).collect(),
        ))
    }

    fn weapon_procedural(&mut self) -> Result<WeaponProceduralTables<'source>, CatalogError> {
        let (tables, evidence) = weapon_procedural_definitions::read(
            self.forge,
            self.projection.original(),
            self.options.filter,
            self.options.cancel,
            &self.collected.item_components.weapon_actions,
        )?;
        self.numbers.extend(evidence.numbers);
        self.collected.ledger.merge(evidence.ledger);
        self.collected.add_failures(evidence.failures);
        Ok(tables)
    }
}
