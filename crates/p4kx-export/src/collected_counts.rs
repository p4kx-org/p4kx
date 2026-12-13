// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::Collected;
use crate::KindSummary;
use crate::selection::Kind;

impl Collected<'_> {
    /// Returns the counts of every kind, in the order of [`Kind::ALL`].
    pub(crate) fn summary(&self, complete: bool) -> Vec<KindSummary> {
        Kind::ALL
            .into_iter()
            .map(|kind| KindSummary {
                kind,
                count: self.count(kind),
                skipped: self.skipped.get(kind.index()).copied().unwrap_or_default(),
                complete: complete || matches!(kind, Kind::Tags | Kind::ShopInventories),
            })
            .collect()
    }

    /// Returns the number of written rows for one catalog kind.
    #[expect(
        clippy::too_many_lines,
        reason = "one exhaustive row count per catalog kind"
    )]
    pub(super) const fn count(&self, kind: Kind) -> usize {
        match kind {
            Kind::Tags => self.tags.count(),
            Kind::Manufacturers => self.manufacturers.len(),
            Kind::Factions => self.factions.len(),
            Kind::LoadoutAssortments => self.loadout_assortments.len(),
            Kind::FactionIdentities => self.faction_identities.len(),
            Kind::Infractions
            | Kind::InfractionSets
            | Kind::Jurisdictions
            | Kind::SecurityNetworkManifests => self.law.count(kind),
            Kind::LocationClasses
            | Kind::LocationFunctions
            | Kind::LocationSizes
            | Kind::LocationResourceSlots
            | Kind::LocationEntityDeclarations
            | Kind::LocationClassRegistries
            | Kind::LocationFunctionRegistries
            | Kind::LocationSizeRegistries
            | Kind::ContractScopes => self.location_vocabulary.count(kind),
            Kind::NpcArchetypes
            | Kind::NpcClassPools
            | Kind::AutoSpawns
            | Kind::AutoSpawnSets
            | Kind::EncounterIndices => self.npc_spawn_definitions.count(kind),
            Kind::Items => self.items.len(),
            Kind::Ships => self.ships.len(),
            Kind::Commodities => self.commodities.len(),
            Kind::Blueprints => self.blueprints.len(),
            Kind::ResourceGroups => self.resource_groups.len(),
            Kind::ResourceTypes => self.resource_types.len(),
            Kind::BlueprintCategories => self.blueprint_categories.len(),
            Kind::BlueprintCategoryLists => self.blueprint_category_lists.len(),
            Kind::ExplosionDefinitions => self.explosion_definitions.len(),
            Kind::InventoryContainers => self.inventory_containers.len(),
            Kind::MedicalItemTierConfigs => self.medical_item_tier_configs.len(),
            Kind::ProceduralPlanetAudio => self.procedural_planet_audio.len(),
            Kind::ResourceNetworkGlobals => self.resource_network_globals.len(),
            Kind::CargoLoadingGlobals => self.cargo_globals.loading.len(),
            Kind::ShopCommodityGlobals => self.cargo_globals.shop.len(),
            Kind::AmmoDefinitions => self.ammo_definitions.len(),
            Kind::GameplayProperties => self.gameplay_properties.len(),
            Kind::QualityDistributions => self.quality.distributions.len(),
            Kind::QualityQuantizations => self.quality.quantizations.len(),
            Kind::BlueprintPools => self.blueprint_pools.len(),
            Kind::DismantleProcesses => self.dismantle_processes.len(),
            Kind::Paints => self.paints.len(),
            Kind::Loadouts => self.loadouts.len(),
            Kind::StarmapObjects => self.starmap_objects.len(),
            Kind::StarmapTypes
            | Kind::StarmapPresets
            | Kind::StarmapAmenities
            | Kind::ArMarkerConfigurations => self.starmap_definitions.count(kind),
            Kind::Contracts => self.contracts.len(),
            Kind::MissionLocationTemplates => self.mission_location_templates.len(),
            Kind::ContractShipSpawns => self.contract_ship_spawns.len(),
            Kind::ContractLocationQueries => self.contract_location_queries.len(),
            Kind::ContractTemplates => self.contract_templates.table.len(),
            Kind::MissionBrokerEntries => self.broker_definitions.table.len(),
            Kind::ContractNpcSpawns => self.contract_npc_spawns.len(),
            Kind::ContractEntitySpawns => self.contract_entity_spawns.len(),
            Kind::MissionPropertySets => self.mission_property_sets.len(),
            Kind::MineableElements => self.mineable_elements.len(),
            Kind::RefiningProcesses => self.refining_processes.len(),
            Kind::MineableCompositions => self.mineable_compositions.len(),
            Kind::MiningGlobalParams => self.mining_global_params.len(),
            Kind::MineableEntities => self.mineable_entities.len(),
            Kind::HarvestableProviderPresets => self.harvestable_provider_presets.len(),
            Kind::HarvestableLocations => self.harvestable_locations.len(),
            Kind::LootContainers => self.loot_containers.len(),
            Kind::Shops => self.shops.len(),
            Kind::ShopInventories => self.shop_inventories.rows.len(),
            Kind::ParticleLibraries => self.particle_libraries.len(),
            Kind::FlareLibraries => self.flare_libraries.len(),
            Kind::SubsumptionEvents => self.subsumption_events.len(),
            Kind::ClientProfileSettings => self.client_profile_count,
            Kind::RadarAudio => self.radar_audio_count,
            Kind::PlanetResources => self.planet_tech.planet_resources.rows.len(),
            Kind::Creatures => self.planet_tech.creatures.rows.len(),
            Kind::ClimateAssets => self.planet_tech.climate_assets.rows.len(),
            Kind::GeologyAssets => self.planet_tech.geology_assets.rows.len(),
            Kind::Ecosystems => self.planet_tech.ecosystems.rows.len(),
            Kind::GeologySets => self.planet_tech.geology_sets.rows.len(),
            Kind::GeologyTextureSets => self.planet_tech.geology_texture_sets.rows.len(),
            Kind::Soils => self.planet_tech.soils.rows.len(),
            Kind::SoilTextureSets => self.planet_tech.soil_texture_sets.rows.len(),
            Kind::ShadingClasses => self.planet_tech.shading_classes.rows.len(),
            Kind::Crafters => self.crafters.len(),
            Kind::FactionReputations
            | Kind::ReputationScopes
            | Kind::ReputationStandings
            | Kind::ReputationPerks
            | Kind::ReputationTriggerRecords
            | Kind::ReputationRewardAmounts
            | Kind::ReputationContexts
            | Kind::MissionTypes
            | Kind::MissionLocalities
            | Kind::MissionScenarios
            | Kind::MissionModuleDeclarations
            | Kind::MissionItems
            | Kind::ContractScenarios
            | Kind::CargoManifests => self.mission_kinds.count(kind),
            Kind::LootTables
            | Kind::LootArchetypes
            | Kind::LootPoolFilters
            | Kind::LootSecondaryChoiceSingleLayers
            | Kind::LootSecondaryChoiceMultiLayers
            | Kind::LootThemes
            | Kind::HierarchicalContextualDataPresets
            | Kind::LootGenerationGlobalParams
            | Kind::SubHarvestableConfigs
            | Kind::SubHarvestableMultiConfigs
            | Kind::LegacyLootTables
            | Kind::LegacyLootArchetypes => self.loot_kinds.count(kind),
        }
    }
}
