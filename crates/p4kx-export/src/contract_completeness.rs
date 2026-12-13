// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::Filter;
use schemars::JsonSchema;
use serde::Serialize;

use crate::contract::every_field_required;

/// The completeness of every kind.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub(crate) struct Completeness<'a> {
    /// The global taxonomy selection, independent of the Entity Filter.
    pub(crate) tags: KindCompleteness<'a>,
    /// The completeness of `manufacturers`.
    pub(crate) manufacturers: KindCompleteness<'a>,
    /// The completeness of `items`.
    pub(crate) items: KindCompleteness<'a>,
    /// The completeness of `ships`.
    pub(crate) ships: KindCompleteness<'a>,
    /// The completeness of `commodities`.
    pub(crate) commodities: KindCompleteness<'a>,
    /// The completeness of `blueprints`.
    pub(crate) blueprints: KindCompleteness<'a>,
    /// The completeness of `resourceGroups`.
    pub(crate) resource_groups: KindCompleteness<'a>,
    /// The completeness of `resourceTypes`.
    pub(crate) resource_types: KindCompleteness<'a>,
    /// The completeness of `blueprintCategories`.
    pub(crate) blueprint_categories: KindCompleteness<'a>,
    /// The ordinary filtered selection of authored category databases.
    pub(crate) blueprint_category_lists: KindCompleteness<'a>,
    /// The completeness of `inventoryContainers`.
    pub(crate) inventory_containers: KindCompleteness<'a>,
    /// The filtered physical medical tier and consumption configuration selection.
    pub(crate) medical_item_tier_configs: KindCompleteness<'a>,
    /// The filtered physical DataForge procedural planet audio selection.
    pub(crate) procedural_planet_audio: KindCompleteness<'a>,
    /// The filtered physical DataForge resource network global selection.
    pub(crate) resource_network_globals: KindCompleteness<'a>,
    /// The filtered physical cargo loading and unloading settings selection.
    pub(crate) cargo_loading_globals: KindCompleteness<'a>,
    /// The filtered physical commodity shop settings selection.
    pub(crate) shop_commodity_globals: KindCompleteness<'a>,
    /// The filtered physical `ExplosionRecord` selection.
    pub(crate) explosion_definitions: KindCompleteness<'a>,
    /// The filtered physical `AmmoParams` selection.
    pub(crate) ammo_definitions: KindCompleteness<'a>,
    /// The completeness of `gameplayProperties`.
    pub(crate) gameplay_properties: KindCompleteness<'a>,
    /// The completeness of `qualityDistributions`.
    pub(crate) quality_distributions: KindCompleteness<'a>,
    /// The completeness of `qualityQuantizations`.
    pub(crate) quality_quantizations: KindCompleteness<'a>,
    /// The completeness of `definitions.blueprintPools`.
    pub(crate) blueprint_pools: KindCompleteness<'a>,
    /// The completeness of `dismantleProcesses`.
    pub(crate) dismantle_processes: KindCompleteness<'a>,
    /// The completeness of `paints`.
    pub(crate) paints: KindCompleteness<'a>,
    /// The selection scope of original loadout assortments.
    pub(crate) loadout_assortments: KindCompleteness<'a>,
    /// The completeness of `loadouts`.
    pub(crate) loadouts: KindCompleteness<'a>,
    /// The completeness of `starmapObjects`.
    pub(crate) starmap_objects: KindCompleteness<'a>,
    /// The completeness of `contracts`.
    pub(crate) contracts: KindCompleteness<'a>,
    /// The completeness of `mineableElements`.
    pub(crate) mineable_elements: KindCompleteness<'a>,
    /// The completeness of `refiningProcesses`.
    pub(crate) refining_processes: KindCompleteness<'a>,
    /// The completeness of `mineableCompositions`.
    pub(crate) mineable_compositions: KindCompleteness<'a>,
    /// The completeness of `miningGlobalParams`.
    pub(crate) mining_global_params: KindCompleteness<'a>,
    /// The completeness of `harvestableProviderPresets`.
    pub(crate) harvestable_provider_presets: KindCompleteness<'a>,
    /// The completeness of `subHarvestableMultiConfigs`.
    pub(crate) sub_harvestable_multi_configs: KindCompleteness<'a>,
    /// The completeness of `harvestableLocations`.
    pub(crate) harvestable_locations: KindCompleteness<'a>,
    /// The completeness of `lootContainers`.
    pub(crate) loot_containers: KindCompleteness<'a>,
    /// The completeness of `shops`.
    pub(crate) shops: KindCompleteness<'a>,
    /// The complete physical inventory file selection, independent of Record filters.
    pub(crate) shop_inventories: KindCompleteness<'a>,
    pub(crate) particle_libraries: KindCompleteness<'a>,
    pub(crate) flare_libraries: KindCompleteness<'a>,
    pub(crate) subsumption_events: KindCompleteness<'a>,
    pub(crate) planet_resources: KindCompleteness<'a>,
    pub(crate) creatures: KindCompleteness<'a>,
    pub(crate) climate_assets: KindCompleteness<'a>,
    pub(crate) geology_assets: KindCompleteness<'a>,
    pub(crate) ecosystems: KindCompleteness<'a>,
    pub(crate) geology_sets: KindCompleteness<'a>,
    pub(crate) geology_texture_sets: KindCompleteness<'a>,
    pub(crate) soils: KindCompleteness<'a>,
    pub(crate) soil_texture_sets: KindCompleteness<'a>,
    pub(crate) shading_classes: KindCompleteness<'a>,
    /// The completeness of `factions`.
    pub(crate) factions: KindCompleteness<'a>,
    /// The completeness of the physical `FactionIdentity` selection.
    pub(crate) faction_identities: KindCompleteness<'a>,
    /// The completeness of `reputationPerks`.
    pub(crate) reputation_perks: KindCompleteness<'a>,
    /// The completeness of `reputationTriggerRecords`.
    pub(crate) reputation_trigger_records: KindCompleteness<'a>,
    /// The completeness of `reputationRewardAmounts`.
    pub(crate) reputation_reward_amounts: KindCompleteness<'a>,
    /// The physical infraction definition selection.
    pub(crate) infractions: KindCompleteness<'a>,
    /// The physical infraction set selection.
    pub(crate) infraction_sets: KindCompleteness<'a>,
    /// The physical jurisdiction selection.
    pub(crate) jurisdictions: KindCompleteness<'a>,
    /// The physical security network manifest selection.
    pub(crate) security_network_manifests: KindCompleteness<'a>,
    pub(crate) location_classes: KindCompleteness<'a>,
    pub(crate) location_functions: KindCompleteness<'a>,
    pub(crate) location_sizes: KindCompleteness<'a>,
    pub(crate) location_resource_slots: KindCompleteness<'a>,
    pub(crate) location_entity_declarations: KindCompleteness<'a>,
    pub(crate) location_class_registries: KindCompleteness<'a>,
    pub(crate) location_function_registries: KindCompleteness<'a>,
    pub(crate) location_size_registries: KindCompleteness<'a>,
    /// The filtered physical contract scope vocabulary.
    pub(crate) contract_scopes: KindCompleteness<'a>,
    pub(crate) npc_archetypes: KindCompleteness<'a>,
    pub(crate) npc_class_pools: KindCompleteness<'a>,
    pub(crate) auto_spawns: KindCompleteness<'a>,
    pub(crate) auto_spawn_sets: KindCompleteness<'a>,
    pub(crate) encounter_indices: KindCompleteness<'a>,
    /// The physical `starmapTypes` selection.
    pub(crate) starmap_types: KindCompleteness<'a>,
    /// The physical `starmapPresets` selection.
    pub(crate) starmap_presets: KindCompleteness<'a>,
    /// The physical `starmapAmenities` selection.
    pub(crate) starmap_amenities: KindCompleteness<'a>,
    /// The physical `arMarkerConfigurations` selection.
    pub(crate) ar_marker_configurations: KindCompleteness<'a>,
    /// The completeness of `factionReputations`.
    pub(crate) faction_reputations: KindCompleteness<'a>,
    /// The completeness of `reputationScopes`.
    pub(crate) reputation_scopes: KindCompleteness<'a>,
    /// The completeness of `reputationStandings`.
    pub(crate) reputation_standings: KindCompleteness<'a>,
    /// The completeness of `reputationContexts`.
    pub(crate) reputation_contexts: KindCompleteness<'a>,
    /// The completeness of `missionTypes`.
    pub(crate) mission_types: KindCompleteness<'a>,
    /// The completeness of `missionLocalities`.
    pub(crate) mission_localities: KindCompleteness<'a>,
    /// The completeness of `contractScenarios`.
    pub(crate) contract_scenarios: KindCompleteness<'a>,
    /// The filtered physical mission module declaration selection.
    pub(crate) mission_module_declarations: KindCompleteness<'a>,
    /// The filtered physical mission item definition selection.
    pub(crate) mission_items: KindCompleteness<'a>,
    /// The filtered physical mission scenario selection.
    pub(crate) mission_scenarios: KindCompleteness<'a>,
    /// The completeness of `lootTables`.
    pub(crate) loot_tables: KindCompleteness<'a>,
    /// The completeness of `lootArchetypes`.
    pub(crate) loot_archetypes: KindCompleteness<'a>,
    /// The completeness of `lootPoolFilters`.
    pub(crate) loot_pool_filters: KindCompleteness<'a>,
    /// The completeness of `lootSecondaryChoiceSingleLayers`.
    pub(crate) loot_secondary_choice_single_layers: KindCompleteness<'a>,
    /// The completeness of `lootSecondaryChoiceMultiLayers`.
    pub(crate) loot_secondary_choice_multi_layers: KindCompleteness<'a>,
    /// The completeness of `lootThemes`.
    pub(crate) loot_themes: KindCompleteness<'a>,
    /// The completeness of `hierarchicalContextualDataPresets`.
    pub(crate) hierarchical_contextual_data_presets: KindCompleteness<'a>,
    /// The completeness of `lootGenerationGlobalParams`.
    pub(crate) loot_generation_global_params: KindCompleteness<'a>,
    /// The completeness of `subHarvestableConfigs`.
    pub(crate) sub_harvestable_configs: KindCompleteness<'a>,
    /// The completeness of `legacyLootTables`.
    pub(crate) legacy_loot_tables: KindCompleteness<'a>,
    /// The completeness of `legacyLootArchetypes`.
    pub(crate) legacy_loot_archetypes: KindCompleteness<'a>,
    /// The completeness of `mineableEntities`.
    pub(crate) mineable_entities: KindCompleteness<'a>,
    /// The completeness of `crafters`.
    pub(crate) crafters: KindCompleteness<'a>,
    /// The completeness of `cargoManifests`.
    pub(crate) cargo_manifests: KindCompleteness<'a>,
    /// The completeness of `missionLocationTemplates`.
    pub(crate) mission_location_templates: KindCompleteness<'a>,
    /// The completeness of `contractShipSpawns`.
    pub(crate) contract_ship_spawns: KindCompleteness<'a>,
    /// The completeness of `contractLocationQueries`.
    pub(crate) contract_location_queries: KindCompleteness<'a>,
    /// The completeness of `contractTemplates`.
    pub(crate) contract_templates: KindCompleteness<'a>,
    /// The completeness of `missionBrokerEntries`.
    pub(crate) mission_broker_entries: KindCompleteness<'a>,
    /// The completeness of `contractNpcSpawns`.
    pub(crate) contract_npc_spawns: KindCompleteness<'a>,
    /// The completeness of `contractEntitySpawns`.
    pub(crate) contract_entity_spawns: KindCompleteness<'a>,
    /// The completeness of `missionPropertySets`.
    pub(crate) mission_property_sets: KindCompleteness<'a>,
    /// The completeness of `shipStoreSlugs`.
    pub(crate) ship_store_slugs: KindCompleteness<'a>,
    /// The physical client profile document selection.
    pub(crate) client_profile_settings: KindCompleteness<'a>,
    /// The physical radar audio XML configuration selection.
    pub(crate) radar_audio: KindCompleteness<'a>,
}

impl<'a> Completeness<'a> {
    /// Returns the completeness that states `completeness` for every kind.
    #[expect(clippy::too_many_lines, reason = "one entry per exported kind")]
    pub(crate) const fn of_every_kind(completeness: KindCompleteness<'a>) -> Self {
        Self {
            tags: KindCompleteness::Complete,
            manufacturers: completeness,
            items: completeness,
            ships: completeness,
            commodities: completeness,
            blueprints: completeness,
            resource_groups: completeness,
            resource_types: completeness,
            blueprint_categories: completeness,
            blueprint_category_lists: completeness,
            explosion_definitions: completeness,
            inventory_containers: completeness,
            medical_item_tier_configs: completeness,
            procedural_planet_audio: completeness,
            resource_network_globals: completeness,
            cargo_loading_globals: completeness,
            shop_commodity_globals: completeness,
            ammo_definitions: completeness,
            gameplay_properties: completeness,
            quality_distributions: completeness,
            quality_quantizations: completeness,
            blueprint_pools: completeness,
            dismantle_processes: completeness,
            paints: completeness,
            loadout_assortments: completeness,
            loadouts: completeness,
            starmap_objects: completeness,
            contracts: completeness,
            mineable_elements: completeness,
            refining_processes: completeness,
            mineable_compositions: completeness,
            mining_global_params: completeness,
            harvestable_provider_presets: completeness,
            sub_harvestable_multi_configs: completeness,
            harvestable_locations: completeness,
            loot_containers: completeness,
            shops: completeness,
            shop_inventories: KindCompleteness::Complete,
            particle_libraries: completeness,
            flare_libraries: completeness,
            subsumption_events: completeness,
            planet_resources: completeness,
            creatures: completeness,
            climate_assets: completeness,
            geology_assets: completeness,
            ecosystems: completeness,
            geology_sets: completeness,
            geology_texture_sets: completeness,
            soils: completeness,
            soil_texture_sets: completeness,
            shading_classes: completeness,
            factions: completeness,
            faction_identities: completeness,
            reputation_perks: completeness,
            reputation_trigger_records: completeness,
            reputation_reward_amounts: completeness,
            infractions: completeness,
            infraction_sets: completeness,
            jurisdictions: completeness,
            security_network_manifests: completeness,
            location_classes: completeness,
            location_functions: completeness,
            location_sizes: completeness,
            location_resource_slots: completeness,
            location_entity_declarations: completeness,
            location_class_registries: completeness,
            location_function_registries: completeness,
            location_size_registries: completeness,
            contract_scopes: completeness,
            npc_archetypes: completeness,
            npc_class_pools: completeness,
            auto_spawns: completeness,
            auto_spawn_sets: completeness,
            encounter_indices: completeness,
            starmap_types: completeness,
            starmap_presets: completeness,
            starmap_amenities: completeness,
            ar_marker_configurations: completeness,
            faction_reputations: completeness,
            reputation_scopes: completeness,
            reputation_standings: completeness,
            reputation_contexts: completeness,
            mission_types: completeness,
            mission_localities: completeness,
            contract_scenarios: completeness,
            mission_scenarios: completeness,
            mission_module_declarations: completeness,
            mission_items: completeness,
            loot_tables: completeness,
            loot_archetypes: completeness,
            loot_pool_filters: completeness,
            loot_secondary_choice_single_layers: completeness,
            loot_secondary_choice_multi_layers: completeness,
            loot_themes: completeness,
            hierarchical_contextual_data_presets: completeness,
            loot_generation_global_params: completeness,
            sub_harvestable_configs: completeness,
            legacy_loot_tables: completeness,
            legacy_loot_archetypes: completeness,
            mineable_entities: completeness,
            crafters: completeness,
            cargo_manifests: completeness,
            mission_location_templates: completeness,
            contract_ship_spawns: completeness,
            contract_location_queries: completeness,
            contract_templates: completeness,
            mission_broker_entries: completeness,
            contract_npc_spawns: completeness,
            contract_entity_spawns: completeness,
            mission_property_sets: completeness,
            ship_store_slugs: completeness,
            client_profile_settings: completeness,
            radar_audio: completeness,
        }
    }
}

/// Whether a kind holds every Record of the Build or only those a Filter selected.
#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
#[serde(tag = "status", rename_all = "camelCase")]
pub(crate) enum KindCompleteness<'a> {
    /// Every Record of the kind is listed; one missing from the catalog was removed from the game.
    Complete,
    /// Only the Records the Filter selected are listed.
    Partial {
        /// The Filter text.
        filter: &'a str,
    },
}

impl<'a> KindCompleteness<'a> {
    pub(crate) fn for_filter(filter: Option<&'a Filter>) -> Self {
        filter.map_or(Self::Complete, |filter| Self::Partial {
            filter: filter.as_str(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Completeness, KindCompleteness};
    use crate::Kind;

    #[test]
    fn every_kind_publishes_its_filter_scope() -> Result<(), serde_json::Error> {
        let complete = serde_json::to_value(KindCompleteness::Complete)?;
        for selection in [
            KindCompleteness::Complete,
            KindCompleteness::Partial { filter: "ships/*" },
        ] {
            let scopes = serde_json::to_value(Completeness::of_every_kind(selection))?;
            let filtered = serde_json::to_value(selection)?;
            for kind in Kind::ALL {
                let expected = match kind {
                    Kind::Tags | Kind::ShopInventories => &complete,
                    _ => &filtered,
                };
                assert_eq!(
                    scopes.get(kind.name()),
                    Some(expected),
                    "selection scope for {}",
                    kind.name()
                );
            }
        }
        Ok(())
    }
}
