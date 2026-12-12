// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, Build, CancelToken, DataForgeEntry, Language, LocalizationNote, SourceInventory,
    SourcedValue,
};
use schemars::JsonSchema;
use serde::Serialize;

use super::{
    BlueprintReward, ContractCooldown, ContractFaction, ContractKey, ContractLocationSet,
    ContractQueryCoverage, ContractWithTitles, FixedReward, GiverFaction, LocationPrerequisite,
    LocationQuery, LocationQueryLink, OfferedAt, ProjectedMissionText, QueryOutput, QueryRequest,
    ReputationGain, StandingRequirement, Stated,
};
use super::{plan, read, read_parsed};
use crate::CatalogError;
use crate::catalog_queries::{CatalogLanguageSelection, CatalogRecordSelection};
use crate::catalog_query_session::{CatalogQuerySession, ParsedCatalogQueries};
use crate::catalog_table::DatasetAvailability;
use crate::catalog_text_contract::{CanonicalText, GameTextRef, PublicNameRef};
use crate::guid_text::CatalogGuid;
use crate::mission_generator::item_reward_results::{
    ContractItemRewardResult, ContractSummaryItemReward,
};
use crate::source_value_catalog::SourceValueRef;

/// Canonical contract identity, offer, run terms, texts and rewards.
#[derive(Debug, JsonSchema, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ContractSummary<'source> {
    /// Relative JSON Pointers to handler, template, reward and standing field origins.
    #[schemars(transform = crate::mission_entry_source::origins::require_fields)]
    pub field_origins: p4kx_extraction::FieldOrigins,
    /// The physical Generator Record position in this Archive.
    pub source_record_index: u32,
    /// The handler occurrence within this Generator, shared with the detailed row.
    pub source_handler: SourceValueRef,
    /// The handler's debug name, when stated.
    pub handler: Option<&'source str>,
    /// The referenced template GUID, including an unresolved reference.
    pub template_guid: Option<CatalogGuid>,
    /// Resolved visibility setting and the layer that supplied it.
    pub hide_in_mobi_glas: Stated<bool>,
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
    pub mission_board_availability: Option<&'source str>,
    /// The handler's declared local generation scope.
    pub local_generator_scope: Option<&'source str>,
    /// The original parent contract identity.
    pub guid: SourcedValue<CatalogGuid>,
    /// The original sub-contract identity, absent on a parent row.
    pub sub_contract_guid: SourcedValue<CatalogGuid>,
    /// The original contract or sub-contract debug name, when stated.
    pub debug_name: Option<&'source str>,
    /// The parent contract's release exclusion flag, when stated.
    pub not_for_release: Option<bool>,
    /// The parent contract's work-in-progress flag, when stated.
    pub work_in_progress: Option<bool>,
    /// Blueprint pool links and their stated chances.
    pub blueprint_rewards: Vec<BlueprintReward>,
    /// Ordered item reward links in the selected result block of this source Record.
    /// Resolve each link with [`ContractSummaries::item_reward`].
    pub item_reward_results: Vec<SourcedValue<SourceValueRef>>,
    /// The ordered successful fixed payouts of the parent contract.
    pub fixed_rewards: SourcedValue<Vec<FixedReward<'source>>>,
    /// The explicit handler faction used for career board matching.
    pub faction: Option<ContractFaction<'source>>,
    /// The faction of the contract and the source of that selection.
    pub giver_faction: Option<GiverFaction<'source>>,
    /// The authored offer locations, including the canonical broker fallback.
    pub offered_at: OfferedAt<'source>,
    /// The nearest stated shareability value and its original layer.
    pub can_be_shared: Stated<bool>,
    /// The resolved cooldown values and their original source layers.
    #[serde(flatten)]
    pub cooldown: ContractCooldown,
    /// The original buy-in amount of the parent contract.
    pub buy_in_amount: SourcedValue<i64>,
    /// Whether the contract can be accepted again after abandoning it and where that is stated.
    pub can_reaccept_after_abandoning: Stated<bool>,
    /// Whether the contract can be accepted again after failing it and where that is stated.
    pub can_reaccept_after_failing: Stated<bool>,
    /// The original minimum standing GUID of the parent contract, when stated.
    pub min_standing_guid: Option<CatalogGuid>,
    /// The original maximum standing GUID of the parent contract, when stated.
    pub max_standing_guid: Option<CatalogGuid>,
    /// Authored faction and scope requirements with standing bounds, in source layer order.
    pub standing_requirements: Vec<StandingRequirement>,
    /// Whether every prerequisite list and member type could be inspected. Check individual group cells separately.
    pub completion_selection_complete: SourcedValue<bool>,
    /// Completion groups, including exclusions and sharing rules from every declared layer.
    pub completion_requirements: SourcedValue<Vec<std::sync::Arc<super::CompletionRequirement>>>,
    /// Declared hauling orders with their source layers and alternatives.
    pub hauling_orders: Vec<super::HaulingOrder<'source>>,
    /// Original location prerequisites, independent of board and rank conditions.
    pub location_prerequisites: Vec<LocationPrerequisite>,
    /// Override arrays in handler, parent and sub-contract order.
    /// Resolve each link with [`ContractSummaries::location_set`].
    pub property_set_guids: Vec<CatalogGuid>,
    /// Links to the authored location queries used by the contract.
    pub location_queries: Vec<LocationQueryLink>,
    /// The contract's ordered reputation amounts granted on success.
    pub reputation_gains: SourcedValue<Vec<ReputationGain<'source>>>,
    /// The protected canonical title key and localized title.
    #[schemars(extend("x-gameText" = true))]
    pub title: ProjectedMissionText<'source>,
    /// The protected canonical description key and localized description.
    #[schemars(extend("x-gameText" = true))]
    pub description: ProjectedMissionText<'source>,
}

impl<'source> ContractSummary<'source> {
    pub(super) fn from_row(
        ContractWithTitles { row, titles }: ContractWithTitles<'source>,
    ) -> Self {
        let base = row.base;
        Self {
            field_origins: base.field_origins,
            source_record_index: base.source.record_index(),
            source_handler: base.source.handler(),
            handler: base.handler,
            handler_index: base.handler_index,
            template_pre_show_objectives: base.template_pre_show_objectives,
            has_calculated_reward_on_success: base.has_calculated_reward_on_success,
            template_guid: base.template_guid,
            hide_in_mobi_glas: base.facts.layered.hide_in_mobi_glas,
            handler_not_for_release: base.handler_not_for_release,
            handler_work_in_progress: base.handler_work_in_progress,
            mission_board_availability: base.mission_board_availability,
            local_generator_scope: base.local_generator_scope,
            guid: base.guid,
            sub_contract_guid: base.sub_contract_guid,
            debug_name: base.debug_name,
            not_for_release: base.not_for_release,
            work_in_progress: base.work_in_progress,
            blueprint_rewards: base.blueprint_rewards,
            item_reward_results: base.item_reward_results,
            fixed_rewards: base.fixed_rewards,
            faction: base.faction,
            giver_faction: base.giver_faction,
            offered_at: base.offered_at,
            can_be_shared: base.facts.layered.can_be_shared,
            cooldown: base.cooldown,
            buy_in_amount: base.facts.buy_in_amount,
            can_reaccept_after_abandoning: base.facts.layered.can_reaccept_after_abandoning,
            can_reaccept_after_failing: base.facts.layered.can_reaccept_after_failing,
            min_standing_guid: base.min_standing_guid,
            max_standing_guid: base.max_standing_guid,
            standing_requirements: base.standing_requirements,
            completion_selection_complete: row.completion_selection_complete,
            completion_requirements: row.completion_requirements,
            hauling_orders: base.hauling_orders,
            location_prerequisites: base.location_prerequisites,
            property_set_guids: base.property_set_guids,
            location_queries: base.location_queries,
            reputation_gains: base.reputation_gains,
            title: titles.title,
            description: titles.description,
        }
    }
}

/// Canonical contract summaries with their location queries and protected text lookups.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct ContractSummaries<'source> {
    /// Original local configuration for referenced handlers, ordered by Record and array slot.
    pub local_generators: Vec<crate::catalog_queries::LocalContractGeneratorConfiguration<'source>>,
    /// The installed Archive Build, when available.
    pub build: Option<Build>,
    /// Availability of the original Generator source family.
    pub availability: DatasetAvailability,
    /// Selected globally canonical contracts in ordinary catalog order.
    pub rows: Vec<ContractSummary<'source>>,
    /// Typed item rewards referenced by the selected summaries, ordered by physical source.
    pub item_rewards: Vec<ContractSummaryItemReward<'source>>,
    /// Authored location queries projected from admitted source dependencies.
    pub location_queries: Vec<LocationQuery>,
    /// Shared override slots and scoped filters in canonical property set GUID order.
    pub location_sets: Vec<ContractLocationSet<'source>>,
    /// Public names published during canonical contract projection.
    pub public_names: Vec<CanonicalText<'source, PublicNameRef>>,
    /// Protected texts published during canonical contract projection.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Requested localization policy, including unavailable locales.
    pub requested_languages: Vec<Language>,
    /// Requested localization payloads actually available and read.
    pub available_languages: Vec<Language>,
    /// Notes from the localization inputs actually consulted.
    pub localization_notes: Vec<LocalizationNote>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Explicit root, dependency, failure and duplicate-selection coverage.
    pub coverage: ContractQueryCoverage<'source>,
}

impl<'source> ContractSummaries<'source> {
    fn from_query(query: QueryOutput<'source>) -> Self {
        Self {
            build: query.build,
            availability: query.availability,
            local_generators: query.projected.local_generators,
            rows: query.projected.summaries,
            item_rewards: query.projected.item_rewards,
            location_queries: query.projected.locations,
            location_sets: query.projected.location_sets,
            public_names: query.public_names,
            game_texts: query.game_texts,
            requested_languages: query.requested_languages,
            available_languages: query.available_languages,
            localization_notes: query.localization_notes,
            source_inventory: query.source_inventory,
            coverage: query.projected.coverage,
        }
    }

    /// Resolves an item reward link in a summary from this snapshot.
    #[must_use]
    pub fn item_reward(
        &self,
        row: &ContractSummary<'_>,
        link: SourceValueRef,
    ) -> Option<&ContractItemRewardResult<'source>> {
        find_item_reward(&self.item_rewards, row, link)
    }
}

pub(super) fn find_item_reward<'read, 'source>(
    rewards: &'read [ContractSummaryItemReward<'source>],
    row: &ContractSummary<'_>,
    link: SourceValueRef,
) -> Option<&'read ContractItemRewardResult<'source>> {
    let index = rewards
        .binary_search_by_key(&(row.source_record_index, link.value_index()), |reward| {
            reward.key()
        })
        .ok()?;
    rewards.get(index).map(|reward| &reward.result)
}

/// Supplies canonical summaries owned by selected physical Generator Records.
/// Publish consumer-owned changes after this function returns successfully.
///
/// # Errors
/// Returns input, source evidence, Archive change or cancellation errors.
pub fn with_contract_summaries<T>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(ContractSummaries<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, languages, cancel)?
        .with_contract_summaries(selection, cancel, inspect)
}

/// Supplies canonical summaries using a decoded Entry from the same Archive.
///
/// # Errors
/// Returns the errors of [`with_contract_summaries`], including source-origin mismatch.
pub fn with_contract_summaries_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(ContractSummaries<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(archive, entry, languages, cancel)?
        .with_contract_summaries(selection, cancel, inspect)
}

/// Supplies the canonical summary for one logical parent or sub-contract identity.
///
/// # Errors
/// Returns the errors of [`with_contract_summaries`].
pub fn with_contract_summary<T>(
    archive: &Archive,
    key: ContractKey,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(ContractSummaries<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, languages, cancel)?
        .with_contract_summary(key, cancel, inspect)
}

/// Supplies one logical summary using a decoded Entry from the same Archive.
///
/// # Errors
/// Returns the errors of [`with_contract_summary`], including source-origin mismatch.
pub fn with_contract_summary_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    key: ContractKey,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(ContractSummaries<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(archive, entry, languages, cancel)?
        .with_contract_summary(key, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies canonical contract summaries for selected physical Generator owners.
    /// Publish consumer-owned changes after the call returns successfully.
    ///
    /// # Errors
    /// Returns input, source evidence, Archive change or cancellation errors.
    pub fn with_contract_summaries<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ContractSummaries<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_contract_summaries(selection, cancel, inspect)
    }

    /// Supplies the canonical summary for one logical parent or sub-contract identity.
    ///
    /// # Errors
    /// Returns the errors of `with_contract_summaries`.
    pub fn with_contract_summary<T>(
        &self,
        key: ContractKey,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ContractSummaries<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_contract_summary(key, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies summaries using this view's retained DataForge indexes.
    ///
    /// # Errors
    /// Returns the errors of `CatalogQuerySession::with_contract_summaries`.
    pub fn with_contract_summaries<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ContractSummaries<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.with_summaries(plan::Lookup::Owners(selection), cancel, inspect)
    }

    /// Supplies one logical summary using this view's retained DataForge indexes.
    ///
    /// # Errors
    /// Returns the errors of `CatalogQuerySession::with_contract_summary`.
    pub fn with_contract_summary<T>(
        &self,
        key: ContractKey,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ContractSummaries<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.with_summaries(plan::Lookup::Logical(key), cancel, inspect)
    }

    fn with_summaries<T>(
        &self,
        selection: plan::Lookup,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ContractSummaries<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            read_parsed(
                archive,
                entry,
                forge,
                QueryRequest {
                    selection,
                    retention: read::Retention::Summaries,
                },
                self.languages(),
                cancel,
                |query| inspect(ContractSummaries::from_query(query)),
            )
        })
    }
}
