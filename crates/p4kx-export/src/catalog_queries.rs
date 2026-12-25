// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective Catalog access through owned readers, scoped callbacks and per-owner visitors.
//!
//! Reuse [`ParsedCatalogQueries`] for calls on the same Archive.

#[cfg(test)]
#[path = "sdk_scope.rs"]
pub(crate) mod sdk_scope;

#[path = "asset_query.rs"]
mod asset_query;
pub use asset_query::AssetReadError;

#[path = "blueprint_category_query.rs"]
mod blueprint_categories;
#[path = "blueprint_category_list_query.rs"]
mod blueprint_category_lists;
#[path = "blueprint_query.rs"]
mod blueprints;
#[path = "catalog_record_selection.rs"]
mod record_selection;
#[path = "unlocalized_record_query.rs"]
mod unlocalized_record_query;

pub use record_selection::{CatalogRecordCoverage, CatalogRecordSelection};

#[path = "cargo_manifest_query.rs"]
pub mod cargo_manifests;
#[path = "commodity_query.rs"]
pub mod commodities;
#[path = "loot_query.rs"]
pub mod loot;

#[path = "faction_identity_query.rs"]
pub mod faction_identities;
pub use self::equipment::factions;

#[path = "item_recovery_query.rs"]
pub mod item_recovery;
#[path = "law_query.rs"]
pub mod law;
#[path = "medical_tier_query.rs"]
pub mod medical;

#[path = "contract_query.rs"]
mod contracts;
pub use contracts::{
    AutoSpawnSettings, AutoSpawns, BlueprintReward, BlueprintSource, BoardCandidateSnapshot,
    BoardCandidateValues, BoardCandidates, BoardSelection, CandidateBoard, CandidateCoverage,
    CandidateFailure, CandidateLocalizationNote, CareerCandidates, CatalogRecordFailure,
    ClassFilter, ClassTarget, ClassTargets, ClueDetails, ClueItemDetails, CompletionRequirement,
    ContractBase, ContractBoardIndex, ContractCooldown, ContractDependencyCoverage,
    ContractDiagnosticExample, ContractEntry, ContractFaction, ContractFacts, ContractKey,
    ContractLocationSet, ContractLocationSlot, ContractOccurrence, ContractQueryCoverage,
    ContractQueryDiagnostic, ContractSnapshot, ContractSummaries, ContractSummariesWithShipSpawns,
    ContractSummary, ContractSummaryValues, ContractSummaryValuesWithShipSpawns,
    ContractValueSelection, ContractValues, ContractWithTitles, CooldownLayers,
    DefinitionReference, DependentProperty, EntitySpawnGroup, EntitySpawnOption, EntitySpawnPool,
    EntitySpawnSlot, FactLayer, FactionFilter, FixedReward, FloatOption, FunctionFilter,
    FunctionTarget, FunctionTargets, GiverFaction, GiverSource, HaulingItem, HaulingItemKind,
    HaulingOrder, HaulingRequirement, HaulingSource, Hostility, IntegerOption, Investigation,
    InvestigationClue, InvestigationClueItem, InvestigationLocation, InvestigationName,
    InvestigationNameSource, InvestigationSuspect, ItemToken, ItemTokenOutcome, LayeredFacts,
    LocationCondition, LocationCount, LocationOverride, LocationPrerequisite, LocationQuery,
    LocationQueryLink, MissionItemGap, MissionPropertyDeclaration, MissionPropertySet,
    MissionPropertyText, MissionReward, MissionTitles, NpcSpawnGroup, NpcSpawnName, NpcSpawnOption,
    NpcSpawnPool, OfferedAt, OptionMetadata, OtherLocationFilter, OwnedReference,
    OwnedReferenceStatus, PickupPlace, ProjectedMissionText, PropertyReference,
    PropertyReferenceStatus, PropertyTarget, PropertyTargets, PropertyValue, PublishedNpcPool,
    RelativeLocationFilter, RelativeTarget, ReputationGain, RequiredIntro, ScopedLocation,
    ShadowedContract, ShipSpawnGroup, ShipSpawnOption, ShipSpawnPool, ShipSpawnSlot, SizeFilter,
    SizeTarget, SizeTargets, SourcePointer, SourceTagList, SpawnClosetSearchOptions,
    SpawnInventoryItem, SpawnLevel, SpawnPoolLink, SpawnTagText, StandingLevel,
    StandingRequirement, Stated, StringOption, TagOption, TagPaths, TagTerm, TimeTrialSplit,
    with_board_candidates, with_board_candidates_from, with_contract, with_contract_from,
    with_contract_summaries, with_contract_summaries_from, with_contract_summary,
    with_contract_summary_from, with_contracts, with_contracts_from,
};

#[path = "catalog_query_build.rs"]
mod query_build;
pub use query_build::QueryBuild;

#[path = "contract_generator_query.rs"]
mod contract_generators;
#[path = "gameplay_property_query.rs"]
mod gameplay_properties;
#[path = "harvest_provider_query.rs"]
mod harvest_provider_presets;
#[path = "item_port_query.rs"]
mod item_ports;
#[path = "manufacturer_query.rs"]
mod manufacturers;
#[path = "mining_definition_query.rs"]
mod mining_definitions;
#[path = "resource_group_query.rs"]
mod resource_groups;
#[path = "entity_tag_query.rs"]
pub mod tags;

/// Canonical mining globals and refining processes without world discovery.
pub use mining_definitions::process_api as mining;
#[path = "contract_location_query_api.rs"]
pub mod contract_locations;
#[path = "contract_scenario_query.rs"]
pub mod contract_scenarios;
#[path = "contract_template_context_query.rs"]
pub mod contract_template_context;
#[path = "crafting_global_query.rs"]
pub mod crafting;
#[path = "location_entity_query.rs"]
mod location_entity_declarations;
#[path = "location_vocabulary_query.rs"]
pub mod location_vocabulary;
#[path = "mission_broker_context_query.rs"]
pub mod mission_broker_context;
#[path = "mission_context_query.rs"]
mod mission_context;
pub use mission_context::{MissionContextRow, MissionContextValues};
#[path = "mission_definition_query.rs"]
pub mod mission_definitions;
#[path = "mission_locality_query.rs"]
mod mission_localities;
#[path = "mission_location_query.rs"]
mod mission_location_templates;
#[path = "mission_property_query.rs"]
pub mod mission_properties;
#[path = "mission_type_query.rs"]
mod mission_types;
#[path = "npc_spawn_definition_query.rs"]
pub mod npc_spawns;
#[path = "quality_query.rs"]
pub mod quality;
#[path = "reputation_query.rs"]
mod reputation;
#[path = "reputation_reward_amount_query.rs"]
mod reputation_reward_amounts;
#[path = "reputation_trigger_query.rs"]
mod reputation_triggers;

/// Canonical original equipment definitions, attachment constraints and bounds.
#[path = "equipment_query.rs"]
pub mod equipment;
pub mod part_index;
pub mod ship_index;
pub mod ship_source_values;
pub mod slot_owner;
mod slot_values;
pub(super) mod values_only;
pub use crate::ship_base::{ShipBaseValue, ShipBaseValues};
pub use values_only::{
    ArchiveValuesOnly, ClientProfileValues, OwnedRecordValues, RecordValues, ValueSelection,
    ValuesOnly,
};
#[path = "starmap_placement_query.rs"]
pub mod starmap;
#[path = "starmap_name_owner_scan.rs"]
pub(crate) mod starmap_name_owners;

#[path = "catalog_language_query.rs"]
pub mod localization;
mod shop_values;
#[path = "shop_inventory_query.rs"]
pub mod shops;

#[path = "guid_linked_definition_read.rs"]
mod guid_linked_definition_read;
#[path = "lazy_loose_records.rs"]
mod lazy_loose_records;
#[path = "loose_definition_query.rs"]
mod loose_definitions;
pub use crate::catalog_read::loose_definition::LooseDefinitionSelection;
pub use loose_definitions::{
    LooseDefinitionFailure, LooseDefinitionSnapshot, LooseDefinitionValues,
};

#[path = "climate_asset_query.rs"]
pub mod climate;
#[path = "planet_creature_query.rs"]
pub mod creatures;
#[path = "planet_geology_asset_query.rs"]
mod geology_asset_query;
#[path = "soil_query.rs"]
pub mod soils;
#[path = "terrain_query.rs"]
pub mod terrain;

/// Selective access to original game-mode configurations.
pub mod game_modes {
    pub use super::equipment::component_definitions::game_modes::{
        ArenaLoadoutAttachment, ArenaLoadoutExplicitItem, ArenaLoadoutItemSlot, ArenaLoadoutLayer,
        ArenaLoadoutPreset, ArenaLoadoutSetup, ArenaLoadoutTeam, ArenaPlayerSpawnProperties,
        ArenaSpawnLoadout, ArenaSpawning, RadarModeParameters, RadarOptionParameters,
        RadarOptionsConfiguration, RadarOptionsSnapshot, ResourceModeFlags,
        ResourceNetworkConfiguration, ResourceNetworkModeParameters, ResourceNetworkParameters,
        ResourceNetworkParametersSnapshot, ShipDestructionRules, SpawnLoadoutPreset,
        SpawnLoadoutPresetsSnapshot, with_radar_options, with_radar_options_from,
        with_resource_network_parameters, with_resource_network_parameters_from,
        with_spawn_loadout_presets, with_spawn_loadout_presets_from,
    };
}

/// Selective access to original weather-related configuration Records.
pub mod weather {
    pub use super::equipment::component_definitions::weather::{
        ElectricalBehavior, ElectricalBehaviorSnapshot, InternalPlanetLightning, LightningBehavior,
        LightningEffect, LightningRange, LightningTargetMode, LightningTargetPayload,
        with_electrical_behaviors, with_electrical_behaviors_from,
    };
}

pub use self::equipment::planet_audio;

#[path = "planet_resource_query.rs"]
pub mod planet_resources;

#[path = "particle_library_query.rs"]
pub mod particle_libraries;

#[path = "flare_library_query.rs"]
pub mod flares;
#[path = "radar_audio_query.rs"]
pub mod radar_audio;
#[path = "subsumption_event_query.rs"]
pub mod subsumption_events;

pub use p4kx_extraction::ProvenanceMode;

pub use crate::canonical_record_header::{CanonicalRecordHeader, CatalogRecordSource};
pub use crate::catalog_query_session::{
    CatalogLanguageSelection, CatalogQuerySession, ParsedCatalogQueries,
};
pub use crate::catalog_record_reference::CatalogRecordReference;
pub use crate::catalog_table::DatasetAvailability;
pub use crate::catalog_text_contract::{CanonicalText, GameTextRef, PublicNameRef, TextForms};
pub use crate::catalog_v3::authored_fields::AuthoredRestriction;
pub use crate::catalog_v3::catalog_item_alignment::{
    AttachmentAxisOptionStatus, ItemPort, ItemPortContainer, PortItemType, PortRestrictions,
};
pub use crate::catalog_v3::faction_definition::FactionText;
pub use crate::catalog_v3::gameplay_property_catalog::{
    DisplayTransformationNodeRef, DisplayTransformationNodeSource, DisplayTransformationPayload,
    DisplayTransformationSource, GameplayProperty, GameplayPropertyFields,
    PropertyNameOverrideConditionPayload, PropertyNameOverrideConditionSource,
    PropertyNameOverrideFields, PropertyNameOverrideSource,
};
pub use crate::catalog_v3::location_classification::LocationClassification;
pub use crate::catalog_v3::location_classification::configuration::{
    LocationAutoSpawnSettings, LocationMissionLimit, LocationMissionModule, LocationSpawnTags,
    MissionInputTags, MissionLocationConfiguration, MissionModuleInput, MissionModuleInputPayload,
    ModuleMissionProperty, ModuleMissionPropertyValue, SpawnInventory, SpawnLimits, SpawnTags,
};
pub use crate::catalog_v3::location_entity_declaration::{
    LocationEntityDeclaration, LocationEntityKind, LocationEntityTags, LocationEntityType,
};
pub use crate::catalog_v3::reputation_blackboard::{
    BlackboardProperty, BlackboardPropertyBody, BlackboardValue,
};
pub use crate::catalog_v3::reputation_faction_definition::{
    FactionReputationDefinition, FactionReputationPresentation, FactionReputationRelations,
};
pub use crate::catalog_v3::reputation_relation::{RelationMarker, ReputationRelation};
pub use crate::catalog_v3::reputation_scope_definition::{
    ScopeDefinition, ScopeStandingMap, StandingLink,
};
pub use crate::catalog_v3::reputation_standing_definition::{
    StandingDefinition, StandingPresentation, StandingProgression,
};
pub use crate::catalog_v3::tag_catalog::OriginalTagPath;
pub use crate::definition_reference::DefinitionStatus;
pub use crate::location_hauling_targets::HaulingTargetBinding;
pub use crate::location_template::{LocationName, MissionLocationTemplate};
pub use crate::manufacturer::{
    ManufacturerAudioTrigger, ManufacturerDefinition, ManufacturerDisplayFeatures,
    ManufacturerLocalization,
};
pub use crate::mission_location_tag::{MissionLocationTag, MissionLocationTagTerm};
pub use crate::resource_number::ResourceNumber;
pub use crate::source_value_catalog::{
    AuthoredField, CatalogGuid, OriginalErrorPool, OriginalErrorTable, OriginalInstanceLocation,
    OriginalValueErrorFacts, SourceArenaOutput, SourceDataType, SourceDeclaration, SourceField,
    SourceNode, SourcePayload, SourceRecordReference, SourceText, SourceValueRef,
    SourceWeakReference, SourceWeakTarget,
};
pub use blueprint_categories::{
    BlueprintCategory, BlueprintCategorySnapshot, read_blueprint_categories,
    read_blueprint_categories_from,
};
pub use blueprint_category_lists::{
    BlueprintCategoryList, BlueprintCategoryListSnapshot, read_blueprint_category_lists,
    read_blueprint_category_lists_from,
};
pub use gameplay_properties::{
    CatalogPublicName, GameplayPropertySnapshot, GameplayPropertyValues, read_gameplay_properties,
    read_gameplay_properties_from,
};
pub use harvest_provider_presets::{
    HarvestableProviderPresetSnapshot, read_harvestable_provider_presets,
    read_harvestable_provider_presets_from,
};

pub use equipment::item_port_visit::{visit_item_ports, visit_item_ports_from};
pub use item_ports::{ItemPortSnapshot, with_item_ports, with_item_ports_from};
pub use location_entity_declarations::{
    LocationEntityDeclarationSnapshot, with_location_entity_declarations,
    with_location_entity_declarations_from,
};
pub use manufacturers::{
    ManufacturerName, ManufacturerNameSnapshot, ManufacturerSnapshot, with_manufacturers,
    with_manufacturers_from,
};
pub use mission_localities::{
    MissionLocalityDefinition, MissionLocalitySnapshot, with_mission_localities,
    with_mission_localities_from,
};
pub use mission_location_templates::{
    MissionLocationTemplateSnapshot, MissionLocationTemplateValues,
    with_mission_location_templates, with_mission_location_templates_from,
};
pub use mission_types::{
    MissionType, MissionTypeSnapshot, with_mission_types, with_mission_types_from,
};
pub use reputation::{
    ReputationContextDefinition, ReputationMatch, ReputationPerk, ReputationPerkCategory,
    ReputationPerkDetails, ReputationPerkEntry, ReputationPerkList, ReputationRankIndex,
    ReputationRows, ReputationScopeContext, ReputationSelection, ReputationSnapshot,
    ReputationValueRows, ReputationValues, SandboxTrigger, SandboxTriggerRecordDefinition,
    StandingRequirementMatch, with_reputation, with_reputation_from,
};
pub use reputation_reward_amounts::{
    ReputationRewardAmountDefinition, ReputationRewardAmountSnapshot,
    with_reputation_reward_amounts, with_reputation_reward_amounts_from,
};
pub use reputation_triggers::{
    ReputationTriggerConfiguration, ReputationTriggerSnapshot, with_reputation_triggers,
    with_reputation_triggers_from,
};

pub use crate::location_condition_kind::LocationConditionKind;
pub use crate::mission_generator::GeneratorDefinition as ContractGeneratorDefinition;
pub use crate::mission_generator::completion_tag_results::ContractCompletionTagResult;
pub use crate::mission_generator::item_properties::GeneratorMissionItemProperty;
pub use crate::mission_generator::item_reward_results::{
    ContractItemRewardResult, ContractSummaryItemReward, ItemRewardTarget,
};
pub use crate::mission_property_set::MissionPropertyLevel;
pub use crate::resource_float::{ResourceFloat32, ResourceFloat64};
pub use crate::resource_integer::ResourceInt64;
pub use crate::template_source_refs::{DeclarationBinding, SourceFieldRef};
pub use crate::template_value_meaning::{
    TemplateDatasetCondition, TemplateMissionItemSelection, TemplateSpecificItems,
};
pub use contract_generators::{
    ContractBoardAvailability, ContractGeneratorFacetSnapshot, ContractGeneratorFacetValues,
    ContractGeneratorProjectionFailure, ContractGeneratorProjectionNote,
    ContractGeneratorReferences, ContractGeneratorSnapshot, ContractGeneratorValues,
    ContractLocationTagTerm, ContractLocationTags, ContractScenarioRequirements,
    LocalContractGeneratorConfiguration, LocalContractGeneratorParams,
    with_contract_generator_facets, with_contract_generator_facets_from, with_contract_generators,
    with_contract_generators_from,
};
pub use mining_definitions::{
    BreakableEntityClass, MineableBaseSignature, MineableBreakable, MineableBreakables,
    MineableBreakablesSnapshot, MineableCompositionSnapshot, MineableElementSnapshot,
    MineableEntity, MineableEntitySnapshot, MineableParameters, MineableRadarProperties,
    MineableSignature, MiningDefinitionSnapshot, ResourceTypeSnapshot, with_mineable_breakables,
    with_mineable_breakables_from, with_mineable_compositions, with_mineable_compositions_from,
    with_mineable_elements, with_mineable_elements_from, with_mineable_entities,
    with_mineable_entities_from, with_resource_types, with_resource_types_from,
};

pub use crate::mining_locations::{CompositionPart, MineableComposition, MineableElement};
pub use crate::quality_source::{
    InlineQuality, QualityBandSource, QualityCurveSource, QualityOverrideFields,
    QualityOverridePayload, QualityOverrideSource, QualityOverridesSource, QualityPayload,
    QualityQuantizationSource, QualityRecordReference, QualitySource,
};
pub use crate::resource_density_source::{
    ResourceDensity, ResourceDensityPayload, ResourceDensitySource, ResourceDensityUnit,
    ResourceDensityUnitPayload, ResourceDensityValue, ResourceMolarMass,
};
pub use crate::resource_property_contract::{
    ResourceCargoSlot, ResourceCraftingData, ResourceProperty, ResourcePropertyPayload,
    ResourceVolatility,
};
pub use crate::resource_type_contract::ResourceDefinition;
pub use blueprints::{
    BlueprintCost, BlueprintCostContext, BlueprintCostMeaning, BlueprintCostPosition,
    BlueprintDefinition, BlueprintDependencyCoverage, BlueprintDependencySelection,
    BlueprintDismantle, BlueprintIngredient, BlueprintModifier, BlueprintModifierRange,
    BlueprintPresentation, BlueprintRangeKind, BlueprintResearch, BlueprintResearchEnvelope,
    BlueprintResearchPointer, BlueprintSnapshot, BlueprintTier, BlueprintUnsupportedRanges,
    BlueprintValues, PhysicalBlueprintRef, with_blueprints, with_blueprints_from,
};

pub use resource_groups::{
    ResourceGroupDefinition, ResourceGroupMembers, ResourceGroupParent,
    ResourceGroupParentSnapshot, ResourceGroupSnapshot, ResourceGroupValues,
    with_resource_group_parents, with_resource_group_parents_from, with_resource_groups,
    with_resource_groups_from,
};
