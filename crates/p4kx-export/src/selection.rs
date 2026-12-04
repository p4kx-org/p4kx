// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

pub use crate::selection_rules::KindRule;
pub(crate) use crate::selection_rules::starts_with_folder;

mod blueprint_selection;
mod exosuit;
mod names;

pub(crate) use exosuit::{
    Exosuit, admit_exosuit, exosuit_control_supported, observe_exosuit_control,
    observe_exosuit_rejection,
};
mod record_leftovers;

pub(crate) use blueprint_selection::{BlueprintSelection, selects_blueprint};

pub(crate) use record_leftovers::is_leftover;
pub use record_leftovers::{EXCLUDED_TOKENS, SHIP_EXCLUDED_TOKENS, is_kind_leftover};

pub(crate) fn legacy_reward_path(path: &str) -> bool {
    starts_with_folder(
        path,
        "libs/foundry/records/reputation/rewards/missionrewards_reputation/",
    )
}

/// A kind of entity in the P4KX catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = crate::schema_vocabulary::open_string_vocabulary)]
#[non_exhaustive]
pub enum Kind {
    /// Manufacturers: `SCItemManufacturer` Records.
    Manufacturers,
    /// Items: `EntityClassDefinition` Records under `entities/scitem` and `entities/legacyitems`.
    Items,
    /// Ships, ground vehicles and supported exosuit `EntityClassDefinition` Records.
    Ships,
    /// Commodities: `EntityClassDefinition` Records under `entities/commodities`.
    Commodities,
    /// Blueprints: `CraftingBlueprintRecord` Records under `crafting/blueprints/crafting`.
    Blueprints,
    /// Resource groups: `ResourceTypeGroup` Records under `resourcetypedatabase`.
    ResourceGroups,
    /// Blueprint categories: `BlueprintCategoryRecord` Records under
    /// `crafting/blueprintcategories`.
    BlueprintCategories,
    /// Gameplay property definitions: `CraftingGameplayPropertyDef` Records under
    /// `crafting/craftedproperties`.
    GameplayProperties,
    /// Quality distributions: `CraftingQualityDistributionRecord` and
    /// `CraftingQualityLocationOverrideRecord` Records under `crafting/qualitydistribution`.
    QualityDistributions,
    /// Quality quantizations: `CraftingQualityQuantizationRecord` Records under
    /// `crafting/qualityquantization`, each linked to the `ResourceType`s that use it.
    QualityQuantizations,
    /// Blueprint pools: `BlueprintPoolRecord` Records under `crafting/blueprintrewards`.
    BlueprintPools,
    /// Dismantle processes: `CraftingBlueprintRecord` Records under
    /// `crafting/blueprints/dismantle` whose process is a `GenericCraftingProcess_Dismantle`.
    DismantleProcesses,
    /// Paints: the items whose `AttachDef.Type` is `Paints`, with the ships they fit. Derived from
    /// the items and ships, so no record-path rule of its own.
    Paints,
    /// Loadouts: the ports of every ship and of every item that has ports, with the Entity the
    /// Default Loadout attaches to each. Derived from the items and ships, so no record-path rule
    /// of its own.
    Loadouts,
    /// Starmap objects: `StarMapObject` Records under `starmap/pu`, each with the position the
    /// system containers place it at.
    StarmapObjects,
    /// Contracts: every contract and every sub contract of the `ContractGenerator` Records under
    /// `contracts/contractgenerator`, one entry each.
    Contracts,
    /// Mineable elements: `MineableElement` Records under `mining/mineableelements`.
    MineableElements,
    /// Refining processes: `RefiningProcess` Records under `refiningprocess`.
    RefiningProcesses,
    /// Mineable compositions: `MineableComposition` Records under
    /// `mining/rockcompositionpresets`.
    MineableCompositions,
    /// Mining global parameters: `MiningGlobalParams` Records under `mining`.
    MiningGlobalParams,
    /// Harvestable provider presets: `HarvestableProviderPreset` Records under
    /// `harvestable/providerpresets`.
    HarvestableProviderPresets,
    /// Physical `SubHarvestableMultiConfigRecord` Records.
    SubHarvestableMultiConfigs,
    /// Harvestable locations: the containers whose `.soc` names a provider preset, with the
    /// starmap object they hang below. Derived from the system containers, so no record-path rule
    /// of its own.
    HarvestableLocations,
    /// Shops: the `ShopBackup` entries of the shop registry `LayerBackups.xml`, with kind and brand
    /// from the shop containers. Derived from Archive files, so no record-path rule of its own.
    Shops,
    /// Factions: `FactionReputation` Records under `factions/factionreputation`.
    FactionReputations,
    /// Reputation scopes: `SReputationScopeParams` Records under `reputation/scopes`.
    ReputationScopes,
    /// Reputation standings: `SReputationStandingParams` Records under `reputation/standings`.
    ReputationStandings,
    /// Reputation contexts: `SReputationContextUI` Records under `reputation/contexts`.
    ReputationContexts,
    /// Mission types: `MissionType` Records under `missiontype`.
    MissionTypes,
    /// Mission localities: `MissionLocality` Records under `missiondata/pu_missionlocality`.
    MissionLocalities,
    /// Contract scenarios: `ScenarioProgress` Records under `contracts/contractscenarios`.
    ContractScenarios,
    /// Loot tables: `LootTableV3Record` Records under `lootgeneration/loottables`.
    LootTables,
    /// Loot archetypes: `LootArchetypeV3Record` Records under `lootgeneration/lootarchetypes`.
    LootArchetypes,
    /// Loot pool filters: `PoolFilterRecord` Records under `lootgeneration/filters`.
    LootPoolFilters,
    /// Physical Loot V3 secondary single-layer choice Records.
    LootSecondaryChoiceSingleLayers,
    /// Physical Loot V3 secondary multi-layer choice Records.
    LootSecondaryChoiceMultiLayers,
    /// Physical Loot theme Records.
    LootThemes,
    /// Physical Hierarchical Contextual Data preset Records.
    HierarchicalContextualDataPresets,
    /// Physical Loot Generation global parameter Records.
    LootGenerationGlobalParams,
    /// Physical `SubHarvestableConfigRecord` Records.
    SubHarvestableConfigs,
    /// Loot containers: the containers whose placing entity carries a multi config, read from the
    /// entity files of the containers below the system containers. Derived from Archive files, so
    /// no record-path rule of its own.
    LootContainers,
    /// Mineable entities: `EntityClassDefinition` Records under `entities/mineable`, the rocks and
    /// deposits with their scan signature.
    MineableEntities,
    /// Older loot tables: `LootTable` Records under `lootgeneration/loottables`, which the
    /// `lootTable` of a slot's `lootConfig` links to.
    LegacyLootTables,
    /// Older loot archetypes: `LootArchetype` Records under `lootgeneration/lootarchetypes`.
    LegacyLootArchetypes,
    /// Crafters: the entities whose `Components` hold a `CrafterComponentParams`. The rule takes
    /// the `EntityClassDefinition` Records under `entities` that no earlier kind takes, so it
    /// comes last; an item, ship or commodity that is a crafter is read from its own Record.
    /// [`Kind::rule`] alone does not select a crafter: the Record must also hold the component.
    Crafters,
    /// Cargo manifests: `CargoManifest` Records under `cargomanifest`.
    CargoManifests,
    /// Mission location templates: `MissionLocationTemplate` Records under
    /// `missiondata/pu_locations`, what a location query of a contract matches by tags.
    MissionLocationTemplates,
    /// Contract ship spawns: the distinct ship spawn descriptions the contracts state. Derived from
    /// the contracts, so no record-path rule of its own.
    ContractShipSpawns,
    /// Contract location queries: the distinct location queries the contracts state. Derived from
    /// the contracts, so no record-path rule of its own.
    ContractLocationQueries,
    /// Contract templates: every `ContractTemplate` Record, whatever its folder, the structure a
    /// contract names in `templateGuid`.
    ContractTemplates,
    /// Mission broker entries: every `MissionBrokerEntry` Record, whatever its folder, the offers
    /// of the mission board.
    MissionBrokerEntries,
    /// Contract NPC spawns: the distinct NPC spawn descriptions. Derived, so no record-path rule.
    ContractNpcSpawns,
    /// Contract entity spawns: the distinct entity spawn descriptions. Derived, so no rule either.
    ContractEntitySpawns,
    /// Authored Generator property arrays, shared by all contract rows that reference them.
    MissionPropertySets,
    /// Resource definitions: `ResourceType` Records under `resourcetypedatabase`.
    ResourceTypes,
    /// Global Tag definitions, with `TagDatabase` roots as source dependencies.
    Tags,
    /// Authored lists: every `BlueprintCategoryDatabaseRecord` under the ordinary Filter.
    BlueprintCategoryLists,
    /// Original offline shop inventory JSON files in the Archive.
    ShopInventories,
    /// Original particle-library XML files in the Archive.
    ParticleLibraries,
    /// Original lens flare library XML files in the Archive.
    FlareLibraries,
    /// Original Subsumption event XML files in the Archive.
    SubsumptionEvents,
    /// Original loose planet resource definitions in the Archive.
    PlanetResources,
    /// Original loose `PlanetTech` fauna definitions in the Archive.
    Creatures,
    /// Original loose `PlanetTech` climate asset definitions.
    ClimateAssets,
    /// Original loose `PlanetTech` geology asset definitions.
    GeologyAssets,
    /// Environment ecosystems authored as loose JSON.
    Ecosystems,
    /// Terrain geology definitions and declared selections.
    GeologySets,
    /// Original geology texture sets.
    GeologyTextureSets,
    /// Original soil definitions and texture-set selectors.
    Soils,
    /// Original soil texture sets.
    SoilTextureSets,
    /// Original climate shading class definitions.
    ShadingClasses,
    /// Reusable physical `ExplosionRecord` definitions.
    ExplosionDefinitions,
    /// Physical ammunition configurations.
    AmmoDefinitions,
    /// All physically typed Faction Records.
    Factions,
    /// Physical `FactionIdentity` Records.
    FactionIdentities,
    /// All physically typed reputation perk-list Records.
    ReputationPerks,
    /// All physical sandbox reputation trigger definition Records.
    ReputationTriggerRecords,
    /// All physical reputation reward amount Records.
    ReputationRewardAmounts,
    /// Physical authored infraction definitions.
    Infractions,
    /// Physical reusable sets of ordered infraction uses.
    InfractionSets,
    /// Physical jurisdiction definitions.
    Jurisdictions,
    /// Physical security network manifest definitions.
    SecurityNetworkManifests,
    /// Physical mission location class definitions.
    LocationClasses,
    /// Physical mission location function definitions.
    LocationFunctions,
    /// Physical mission location size definitions.
    LocationSizes,
    /// Physical location resource slot definitions.
    LocationResourceSlots,
    /// Physical declarations of entities used by mission locations and delivery targets.
    LocationEntityDeclarations,
    /// Physical mission location class registries.
    LocationClassRegistries,
    /// Physical mission location function registries.
    LocationFunctionRegistries,
    /// Physical mission location size registries.
    LocationSizeRegistries,
    /// Physical NPC archetype Records.
    NpcArchetypes,
    /// Physical weighted NPC class pool Records.
    NpcClassPools,
    /// Physical automatic spawn Records.
    AutoSpawns,
    /// Physical ordered spawn set Records.
    AutoSpawnSets,
    /// Physical encounter index Records.
    EncounterIndices,
    /// All physical inventory storage Records.
    InventoryContainers,
    /// Physical shared medical tier and consumption configuration Records.
    MedicalItemTierConfigs,
    /// Physical DataForge procedural planet audio configuration Records.
    ProceduralPlanetAudio,
    /// Physical DataForge resource network global definitions.
    ResourceNetworkGlobals,
    /// Physical starmap object type definitions.
    StarmapTypes,
    /// Physical starmap preset definitions.
    StarmapPresets,
    /// Physical starmap amenity definitions.
    StarmapAmenities,
    /// Physical `MissionScenario` Records selected by their exact type.
    MissionScenarios,
    /// Physical module declarations linked by objective handlers and other modules.
    MissionModuleDeclarations,
    /// Physical authored mission item definitions.
    MissionItems,
    /// Physical global definitions of the authored contract scope labels and icons.
    ContractScopes,
    /// Physical DataForge cargo-loading settings Records.
    CargoLoadingGlobals,
    /// Physical DataForge commodity shop settings Records.
    ShopCommodityGlobals,
    /// Authored general and VR client profile attribute files.
    ClientProfileSettings,
    /// Authored `RadarAudioData` XML configurations.
    RadarAudio,
    /// Physical authored loadout assortment Records.
    LoadoutAssortments,
}

impl Kind {
    /// Every kind, in the order of the catalog.
    pub const ALL: [Self; 111] = [
        Self::Manufacturers,
        Self::Items,
        Self::Ships,
        Self::Commodities,
        Self::Blueprints,
        Self::ResourceGroups,
        Self::BlueprintCategories,
        Self::GameplayProperties,
        Self::QualityDistributions,
        Self::QualityQuantizations,
        Self::BlueprintPools,
        Self::DismantleProcesses,
        Self::Paints,
        Self::Loadouts,
        Self::StarmapObjects,
        Self::Contracts,
        Self::MineableElements,
        Self::RefiningProcesses,
        Self::MineableCompositions,
        Self::MiningGlobalParams,
        Self::HarvestableProviderPresets,
        Self::SubHarvestableMultiConfigs,
        Self::HarvestableLocations,
        Self::Shops,
        Self::FactionReputations,
        Self::ReputationScopes,
        Self::ReputationStandings,
        Self::ReputationContexts,
        Self::MissionTypes,
        Self::MissionLocalities,
        Self::ContractScenarios,
        Self::LootTables,
        Self::LootArchetypes,
        Self::LootPoolFilters,
        Self::LootSecondaryChoiceSingleLayers,
        Self::LootSecondaryChoiceMultiLayers,
        Self::LootThemes,
        Self::HierarchicalContextualDataPresets,
        Self::LootGenerationGlobalParams,
        Self::SubHarvestableConfigs,
        Self::LootContainers,
        Self::MineableEntities,
        Self::LegacyLootTables,
        Self::LegacyLootArchetypes,
        Self::Crafters,
        Self::CargoManifests,
        Self::MissionLocationTemplates,
        Self::ContractShipSpawns,
        Self::ContractLocationQueries,
        Self::ContractTemplates,
        Self::MissionBrokerEntries,
        Self::ContractNpcSpawns,
        Self::ContractEntitySpawns,
        Self::MissionPropertySets,
        Self::ResourceTypes,
        Self::Tags,
        Self::BlueprintCategoryLists,
        Self::ShopInventories,
        Self::ParticleLibraries,
        Self::FlareLibraries,
        Self::SubsumptionEvents,
        Self::PlanetResources,
        Self::Creatures,
        Self::ClimateAssets,
        Self::GeologyAssets,
        Self::Ecosystems,
        Self::GeologySets,
        Self::GeologyTextureSets,
        Self::Soils,
        Self::SoilTextureSets,
        Self::ShadingClasses,
        Self::ExplosionDefinitions,
        Self::AmmoDefinitions,
        Self::Factions,
        Self::FactionIdentities,
        Self::ReputationPerks,
        Self::ReputationTriggerRecords,
        Self::ReputationRewardAmounts,
        Self::Infractions,
        Self::InfractionSets,
        Self::Jurisdictions,
        Self::SecurityNetworkManifests,
        Self::LocationClasses,
        Self::LocationFunctions,
        Self::LocationSizes,
        Self::LocationResourceSlots,
        Self::LocationEntityDeclarations,
        Self::LocationClassRegistries,
        Self::LocationFunctionRegistries,
        Self::LocationSizeRegistries,
        Self::NpcArchetypes,
        Self::NpcClassPools,
        Self::AutoSpawns,
        Self::AutoSpawnSets,
        Self::EncounterIndices,
        Self::InventoryContainers,
        Self::MedicalItemTierConfigs,
        Self::ProceduralPlanetAudio,
        Self::ResourceNetworkGlobals,
        Self::StarmapTypes,
        Self::StarmapPresets,
        Self::StarmapAmenities,
        Self::MissionScenarios,
        Self::MissionModuleDeclarations,
        Self::MissionItems,
        Self::ContractScopes,
        Self::CargoLoadingGlobals,
        Self::ShopCommodityGlobals,
        Self::ClientProfileSettings,
        Self::RadarAudio,
        Self::LoadoutAssortments,
    ];
}

#[cfg(test)]
mod tests;
