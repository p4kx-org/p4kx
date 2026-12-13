// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use schemars::JsonSchema;
use serde::Serialize;

use crate::catalog_text_contract::GameTextRef;
use crate::contract::every_field_required;
use crate::contract_facts::{ContractFacts, RequiredIntro};
use crate::contract_hauling::HaulingOrder;
use crate::contract_offer::{BlueprintReward, GiverFaction, OfferedAt};
use crate::contract_reward::FixedReward;
use crate::guid_text::CatalogGuid;
use crate::mission_cooldown::ContractCooldown;
use crate::mission_generator::ContractOccurrence;
use crate::mission_titles::MissionTitles;
use crate::resource_integer::ResourceInt64;
use crate::source_value_catalog::SourceValueRef;
use crate::spawn_model::{LocationPrerequisite, LocationQueryLink, SpawnPoolLink};

/// One contract projection and its separately published title and description.
#[derive(Debug)]
#[non_exhaustive]
pub struct ContractWithTitles<'source> {
    /// The row of this projection.
    pub row: ContractEntry<'source>,
    /// The titles of this projection.
    pub titles: MissionTitles<'source>,
}

/// A contract projection with its resolved intro requirements.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct ContractEntry<'source> {
    /// The base of this projection.
    #[serde(flatten)]
    pub base: ContractBase<'source>,
    /// Whether every prerequisite list and member type could be inspected. Check individual group cells separately.
    pub completion_selection_complete: SourcedValue<bool>,
    /// Authored completion groups in layer and physical prerequisite order.
    pub completion_requirements:
        SourcedValue<Vec<std::sync::Arc<crate::mission_intros::CompletionRequirement>>>,
    /// The completed-contract tags required by the handler, contract and sub contract in source order.
    pub required_intros: SourcedValue<Vec<RequiredIntro>>,
}

/// A contract or sub contract projected from its original layers.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ContractBase<'a> {
    /// Relative JSON Pointers to handler, template, reward and standing field origins.
    #[schemars(transform = crate::mission_entry_source::origins::require_fields)]
    pub field_origins: p4kx_extraction::FieldOrigins,
    /// The actual owner and original source positions of this row.
    pub source: ContractOccurrence,
    /// The original `id` of the contract.
    pub guid: SourcedValue<CatalogGuid>,
    /// The original `id` of this sub contract, absent on the parent row.
    pub sub_contract_guid: SourcedValue<CatalogGuid>,
    /// The record guid of this projection.
    #[serde(skip)]
    pub record_guid: CatalogGuid,
    /// The physical generator Record path shared by this contract and its children.
    #[serde(skip)]
    pub record_path: &'a str,
    /// The `debugName` of the contract, `null` when it has none.
    pub debug_name: Option<&'a str>,
    /// The `debugName` of the handler that holds the contract, `null` when it has none.
    pub handler: Option<&'a str>,
    /// Zero-based slot in the original Generator array, including preceding null slots.
    pub handler_index: usize,
    /// The referenced template's objective preview setting, when stated.
    pub template_pre_show_objectives: Option<bool>,
    /// Whether the selected result list declares a calculated reward on success.
    pub has_calculated_reward_on_success: Option<bool>,
    /// The handler's own release exclusion, when stated.
    pub handler_not_for_release: Option<bool>,
    /// The handler's own work-in-progress flag, when stated.
    pub handler_work_in_progress: Option<bool>,
    /// Board availability from the handler's default availability.
    pub mission_board_availability: Option<&'a str>,
    /// The handler's declared local generation scope.
    pub local_generator_scope: Option<&'a str>,
    /// The GUID of the `ContractTemplate` Record the contract names, `null` when it names none.
    pub template_guid: Option<CatalogGuid>,
    /// The GUID of the `MissionBrokerEntry` Record the contract names in `missionBrokerEntry`, an
    /// entry of `missionBrokerEntries`; `null` when it names none.
    pub broker_entry_guid: Option<CatalogGuid>,
    /// Whether the contract is marked `notForRelease`, `null` when the flag is absent.
    pub not_for_release: Option<bool>,
    /// Whether the contract is marked `workInProgress`, `null` when the flag is absent.
    pub work_in_progress: Option<bool>,
    /// The GUID of the `MissionType` Record: the override of the sub contract, else of the
    /// contract, else of the handler, else the type of the template, else the type of the
    /// contract's `MissionBrokerEntry`; `null` when there is none.
    pub mission_type_guid: Option<CatalogGuid>,
    /// The localised name of the mission type.
    #[schemars(extend("x-gameText" = true))]
    pub mission_type: Option<SourcedValue<GameTextRef>>,
    /// The `Contractor` string parameter of the first level that states one (sub contract,
    /// contract, handler): the text the game shows as the giver of the contract, e.g. the
    /// agency, when the contract has no faction reputation.
    #[schemars(extend("x-gameText" = true))]
    pub contractor: SourcedValue<GameTextRef>,
    /// The `factionReputation` of the handler, as stored: the faction of a contract that has no
    /// reputation result, e.g. the collector's. `null` when the handler names none.
    pub faction: Option<ContractFaction<'a>>,
    /// All resolved starmap objects where the contract is offered or picked up: those of the
    /// `MissionLocality` and location prerequisites of the sub contract (else of the contract and
    /// its handler), a star left out, the star system first, then planets and moons, then the
    /// rest, each group in stored order. When none of those is left (nothing named, or only stars
    /// or objects missing from `starmapObjects`), the `locationMissionAvailable` of the contract's
    /// `MissionBrokerEntry`. Empty when that names none either or the starmap objects are not part
    /// of the catalog build.
    pub pickup_places: Vec<PickupPlace<'a>>,
    /// Every authored place the contract is offered at: the localities
    /// and location objects of the same prerequisites, as stated.
    pub offered_at: OfferedAt<'a>,
    /// The faction of the contract and where it was found: `faction` (source `handler`), else the
    /// first reputation amount granted on success that is positive (`reputationResult`; a negative
    /// amount names a rival), else the first reputation prerequisite that is no exclusion
    /// (`reputationPrerequisite`). `null` when none names a faction. `faction` itself stays the
    /// handler's value.
    pub giver_faction: Option<GiverFaction<'a>>,
    /// The blueprint pools the contract hands out, from its own resolved results: those of the
    /// sub contract when it states any, else of the contract. A contract that hands out none
    /// has an empty list.
    pub blueprint_rewards: Vec<BlueprintReward>,
    /// Links to the physical item rewards in the selected result block.
    pub item_reward_results: Vec<SourcedValue<SourceValueRef>>,
    /// The reputation the contract grants on success, one entry per amount: the results whose
    /// first mission result (success) is set. A result that fires on failure only is left out; an
    /// amount may be negative (a success that costs standing with a rival, as stored).
    pub reputation_gains: SourcedValue<Vec<ReputationGain<'a>>>,
    /// The `minStanding` of the contract: the lowest standing that is offered it, the `guid` of an
    /// entry of `reputationStandings`; `null` when the contract states none. A sub contract
    /// shares the contract's value.
    pub min_standing_guid: Option<CatalogGuid>,
    /// The `maxStanding` of the contract: the highest standing that is offered it; `null` when
    /// the contract states none. A sub contract shares the contract's value.
    pub max_standing_guid: Option<CatalogGuid>,
    /// The `ContractPrerequisite_Reputation` prerequisites of the handler, the contract and the
    /// sub contract, in that order and as stored. The catalog does not decide how they combine.
    pub standing_requirements: Vec<StandingRequirement>,
    /// The cooldown fields and the level that states them.
    #[serde(flatten)]
    pub cooldown: ContractCooldown,
    /// What the contract has to haul: per `missionVariableName` the hauling orders property of the
    /// nearest level (sub contract, contract, handler, template), then the orders of the hauling
    /// objectives of the template, else of the `MissionBrokerEntry`. Empty for a contract that
    /// hauls nothing. Where to pick up and drop off is not stated here: the game fills those
    /// properties in when the mission starts.
    pub hauling_orders: Vec<HaulingOrder<'a>>,
    /// The time to complete, buy-in, sharing, legality and availability facts of the contract.
    #[serde(flatten)]
    pub facts: ContractFacts,
    /// The ship spawn descriptions the contract states, one per `missionVariableName`, ordered by
    /// variable: the first of sub contract, contract, handler and template that states the
    /// variable wins; a description without a group is left out.
    pub ship_spawns: Vec<SpawnPoolLink>,
    /// The NPC spawn descriptions the contract states, resolved like `shipSpawns`: `poolGuid` is an
    /// entry of `contractNpcSpawns`.
    pub npc_spawns: Vec<SpawnPoolLink>,
    /// The entity spawn descriptions the contract states, resolved like `shipSpawns`: `poolGuid` is
    /// an entry of `contractEntitySpawns`.
    pub entity_spawns: Vec<SpawnPoolLink>,
    /// The location queries the contract states, resolved like `shipSpawns`. The game runs a
    /// query when the mission starts; the catalog does not.
    pub location_queries: Vec<LocationQueryLink>,
    /// Authored handler, contract and sub-contract property sets in that source-level order.
    pub property_set_guids: Vec<CatalogGuid>,
    /// The `ContractPrerequisite_LocationProperty` prerequisites of handler, contract and sub
    /// contract, in that order and as stored: the contract is offered at the location the named
    /// variable of `locationQueries` resolves to. On LIVE four contracts (the North Rock PVP
    /// bounties) name a variable no query states.
    pub location_prerequisites: Vec<LocationPrerequisite>,
    /// The parent contract's ordered successful fixed payouts and their membership evidence.
    pub fixed_rewards: SourcedValue<Vec<FixedReward<'a>>>,
}

/// The level at which a prerequisite is stated.
#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = crate::schema_vocabulary::open_string_vocabulary)]
#[non_exhaustive]
pub enum StandingLevel {
    /// The `defaultAvailability` of the handler.
    Handler,
    /// The `additionalPrerequisites` of the contract.
    Contract,
    /// The `additionalPrerequisites` of the sub contract.
    SubContract,
}

/// A reputation prerequisite of a contract.
#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct StandingRequirement {
    /// Where the prerequisite is stated.
    pub level: StandingLevel,
    /// The `exclude` flag as stored, `null` when absent.
    pub exclude: Option<bool>,
    /// Whether sharing includes this prerequisite, when stated.
    pub include_prerequisite_when_sharing: Option<bool>,
    /// The `factionReputation` the prerequisite is about, `null` when it names none.
    pub faction_reputation_guid: Option<CatalogGuid>,
    /// The `scope`, `null` when the prerequisite names none.
    pub scope_guid: Option<CatalogGuid>,
    /// The `minStanding`, `null` when the prerequisite names none.
    pub min_standing_guid: Option<CatalogGuid>,
    /// The `maxStanding`, `null` when the prerequisite names none.
    pub max_standing_guid: Option<CatalogGuid>,
}

/// The faction a handler names for its contracts.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct ContractFaction<'a> {
    /// The GUID of the faction reputation Record.
    pub guid: CatalogGuid,
    /// The Record name of the faction reputation, e.g. `factionreputation_wikelo`.
    pub name: &'a str,
    /// The faction reputation's protected display-name cell, or null if the target is unavailable.
    #[schemars(extend("x-gameText" = true))]
    pub display_name: Option<SourcedValue<GameTextRef>>,
}

/// A place a contract is picked up at: an object of the starmap.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct PickupPlace<'a> {
    /// The `guid` of the entry of `starmapObjects`.
    pub starmap_object_guid: CatalogGuid,
    /// The type of the starmap object, e.g. `Planet`.
    pub object_type: Option<&'a str>,
    /// The selected starmap object's canonical name cell, or null if the object is unavailable.
    #[schemars(extend("x-gameText" = true))]
    pub place: Option<SourcedValue<GameTextRef>>,
}

/// One reputation amount a contract grants on success.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct ReputationGain<'a> {
    /// The original faction reputation Record GUID.
    pub faction_reputation_guid: SourcedValue<CatalogGuid>,
    /// The final path component of the selected faction reputation Record.
    pub faction_reputation_name: SourcedValue<&'a str>,
    /// The original reputation scope Record GUID.
    pub scope_guid: SourcedValue<CatalogGuid>,
    /// The final path component of the selected reputation scope Record.
    pub scope_name: SourcedValue<&'a str>,
    /// The selected Reward's original `reputationAmount` as signed decimal text.
    pub amount: SourcedValue<ResourceInt64>,
}
