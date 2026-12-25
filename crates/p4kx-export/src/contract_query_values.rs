// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Contract reads without optional field and dependency assessments.

use p4kx_extraction::{
    Build, CancelToken, EvidenceMode, EvidenceStatus, Language, LocalizationNote,
};

use super::contract_summaries_with_ship_spawns::ShipEncounters;
use super::plan::Lookup;
use super::read::Retention;
use super::{
    CatalogRecordFailure, CatalogRecordSelection, ContractEntry, ContractKey, ContractLocationSet,
    ContractQueryCoverage, ContractQueryDiagnostic, ContractSummary, EntitySpawnPool,
    LocationOverride, LocationQuery, MissionPropertySet, MissionTitles, PublishedNpcPool,
    QueryOutput, QueryRequest, ShadowedContract, ShipSpawnPool, SpawnPoolLink, local_lookup,
    location_summary, summary,
};
use crate::CatalogError;
use crate::catalog_queries::{
    ContractGeneratorDefinition, ContractItemRewardResult, ContractSummaryItemReward,
    LocalContractGeneratorConfiguration, ValueSelection, ValuesOnly,
};
use crate::catalog_query_session;
use crate::catalog_table::DatasetAvailability;
use crate::catalog_text_contract::{CanonicalText, GameTextRef, PublicNameRef};
use crate::guid_text::CatalogGuid;
use crate::source_value_catalog::SourceValueRef;

/// Observed failures and global selection decisions without a completeness assessment.
#[derive(Debug)]
#[non_exhaustive]
pub struct ContractValueSelection<'source> {
    /// Physical selection failures among the requested owners.
    pub selected: ValueSelection,
    /// Unreadable headers encountered while looking for related owners.
    pub unreadable_headers: Vec<u32>,
    /// Generator candidates that could not be surveyed.
    pub survey_failures: Vec<CatalogRecordFailure<'source>>,
    /// Referenced candidates that could not be read.
    pub forward_failures: Vec<CatalogRecordFailure<'source>>,
    /// Failed Generator and dependency projections.
    pub projection_failures: Vec<CatalogRecordFailure<'source>>,
    /// Selected rows replaced by a global winner.
    pub shadowed_candidates: Vec<ShadowedContract>,
    /// Diagnostics encountered while interpreting the selected data.
    pub diagnostics: Vec<ContractQueryDiagnostic>,
}

impl<'source> ContractValueSelection<'source> {
    fn from_coverage(coverage: ContractQueryCoverage<'source>) -> Self {
        Self {
            selected: ValueSelection::physical(coverage.selected),
            unreadable_headers: coverage.dependencies.unreadable_headers,
            survey_failures: coverage.dependencies.survey_failures,
            forward_failures: coverage.dependencies.forward_failures,
            projection_failures: coverage.projection_failures,
            shadowed_candidates: coverage.shadowed_candidates,
            diagnostics: coverage.diagnostics,
        }
    }
}

/// Detailed contract values and their typed dependencies without source assessment.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct ContractValues<'source> {
    /// Build of the Archive.
    pub build: Option<Build>,
    /// Presence of the Generator declaration.
    pub availability: DatasetAvailability,
    /// Canonical contracts in catalog order.
    pub rows: Vec<ContractEntry<'source>>,
    /// Titles and descriptions in the same order as the contracts.
    pub mission_titles: Vec<MissionTitles<'source>>,
    /// Configurations linked to the returned handlers.
    pub local_generators: Vec<LocalContractGeneratorConfiguration<'source>>,
    /// Selected physical definitions in source order.
    pub generators: Vec<ContractGeneratorDefinition<'source>>,
    /// Additional definitions needed for selection and intro joins.
    pub dependency_generators: Vec<ContractGeneratorDefinition<'source>>,
    /// Authored property sets retained by the selection.
    pub mission_property_sets: Vec<MissionPropertySet<'source>>,
    /// Ship spawn descriptions.
    pub ship_spawns: Vec<ShipSpawnPool>,
    /// NPC spawn descriptions.
    pub npc_spawns: Vec<PublishedNpcPool>,
    /// Entity spawn descriptions.
    pub entity_spawns: Vec<EntitySpawnPool>,
    /// Authored location queries.
    pub location_queries: Vec<LocationQuery>,
    /// Public names reached during projection.
    pub public_names: Vec<CanonicalText<'source, PublicNameRef>>,
    /// Protected texts reached during projection.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Languages requested for the session.
    pub requested_languages: Vec<Language>,
    /// Requested languages actually read.
    pub available_languages: Vec<Language>,
    /// Problems encountered reading the translations.
    pub localization_notes: Vec<LocalizationNote>,
    /// Physical selection decisions and observed errors.
    pub selection: ContractValueSelection<'source>,
    /// Field and dependency assessment status.
    pub evidence: EvidenceStatus,
}

impl<'source> ContractValues<'source> {
    fn from_query(query: QueryOutput<'source>) -> Self {
        let projected = query.projected;
        Self {
            build: query.build,
            availability: query.availability,
            rows: projected.rows,
            mission_titles: projected.titles,
            local_generators: projected.local_generators,
            generators: projected.generators,
            dependency_generators: projected.dependency_generators,
            mission_property_sets: projected.property_sets,
            ship_spawns: projected.ships,
            npc_spawns: projected.npcs,
            entity_spawns: projected.entities,
            location_queries: projected.locations,
            public_names: query.public_names,
            game_texts: query.game_texts,
            requested_languages: query.requested_languages,
            available_languages: query.available_languages,
            localization_notes: query.localization_notes,
            selection: ContractValueSelection::from_coverage(projected.coverage),
            evidence: EvidenceStatus::Unassessed,
        }
    }

    /// Finds the local configuration of the row's physical handler.
    #[must_use]
    pub fn local_generator(
        &self,
        row: &ContractEntry<'_>,
    ) -> Option<&LocalContractGeneratorConfiguration<'source>> {
        local_lookup::details(&self.local_generators, row)
    }
}

/// Canonical summaries and their linked tables without source assessment.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct ContractSummaryValues<'source> {
    /// Build of the Archive.
    pub build: Option<Build>,
    /// Presence of the Generator declaration.
    pub availability: DatasetAvailability,
    /// Canonical summaries in catalog order.
    pub rows: Vec<ContractSummary<'source>>,
    /// Configurations linked to the returned handlers.
    pub local_generators: Vec<LocalContractGeneratorConfiguration<'source>>,
    /// Linked item rewards in physical order.
    pub item_rewards: Vec<ContractSummaryItemReward<'source>>,
    /// Authored location queries.
    pub location_queries: Vec<LocationQuery>,
    /// Linked override arrays in canonical GUID order.
    pub location_sets: Vec<ContractLocationSet<'source>>,
    /// Public names reached during projection.
    pub public_names: Vec<CanonicalText<'source, PublicNameRef>>,
    /// Protected texts reached during projection.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Languages requested for the session.
    pub requested_languages: Vec<Language>,
    /// Requested languages actually read.
    pub available_languages: Vec<Language>,
    /// Problems encountered reading the translations.
    pub localization_notes: Vec<LocalizationNote>,
    /// Physical selection decisions and observed errors.
    pub selection: ContractValueSelection<'source>,
    /// Field and dependency assessment status.
    pub evidence: EvidenceStatus,
}

impl<'source> ContractSummaryValues<'source> {
    fn from_query(query: QueryOutput<'source>) -> Self {
        let projected = query.projected;
        Self {
            build: query.build,
            availability: query.availability,
            rows: projected.summaries,
            local_generators: projected.local_generators,
            item_rewards: projected.item_rewards,
            location_queries: projected.locations,
            location_sets: projected.location_sets,
            public_names: query.public_names,
            game_texts: query.game_texts,
            requested_languages: query.requested_languages,
            available_languages: query.available_languages,
            localization_notes: query.localization_notes,
            selection: ContractValueSelection::from_coverage(projected.coverage),
            evidence: EvidenceStatus::Unassessed,
        }
    }

    /// Finds the local configuration of the row's physical handler.
    #[must_use]
    pub fn local_generator(
        &self,
        row: &ContractSummary<'_>,
    ) -> Option<&LocalContractGeneratorConfiguration<'source>> {
        local_lookup::summary(&self.local_generators, row)
    }

    /// Resolves an item reward link within its physical owner.
    #[must_use]
    pub fn item_reward(
        &self,
        row: &ContractSummary<'_>,
        link: SourceValueRef,
    ) -> Option<&ContractItemRewardResult<'source>> {
        summary::find_item_reward(&self.item_rewards, row, link)
    }

    /// Finds a linked override array.
    #[must_use]
    pub fn location_set(&self, guid: CatalogGuid) -> Option<&ContractLocationSet<'_>> {
        location_summary::find(&self.location_sets, guid)
    }

    /// Searches the sub-contract, parent and handler for the nearest declaration.
    #[must_use]
    pub fn location_override(
        &self,
        row: &ContractSummary<'_>,
        variable: &str,
    ) -> LocationOverride<'_> {
        location_summary::resolve(&self.location_sets, row, variable)
    }
}

/// Summary values with each winning row's Ship links and the referenced pools.
#[derive(Debug)]
#[must_use]
pub struct ContractSummaryValuesWithShipSpawns<'source> {
    summaries: ContractSummaryValues<'source>,
    encounters: ShipEncounters,
}

impl<'source> ContractSummaryValuesWithShipSpawns<'source> {
    /// Borrows the summaries and selection diagnostics.
    #[must_use]
    pub const fn summaries(&self) -> &ContractSummaryValues<'source> {
        &self.summaries
    }

    /// Pairs every winning row with its ordered Ship links, including empty slices.
    pub fn rows(
        &self,
    ) -> impl ExactSizeIterator<Item = (&ContractSummary<'source>, &[SpawnPoolLink])> {
        self.encounters.rows(&self.summaries.rows)
    }

    /// Borrows the referenced pools in canonical GUID order.
    #[must_use]
    pub fn ship_spawns(&self) -> &[ShipSpawnPool] {
        &self.encounters.pools
    }
}

impl ValuesOnly<'_, '_> {
    /// Supplies detailed contract values owned by selected physical Generators.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_contracts<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ContractValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.contract_values(
            Lookup::Owners(selection),
            Retention::Details,
            cancel,
            |query| inspect(ContractValues::from_query(query)),
        )
    }

    /// Supplies the winning detailed values for a logical parent or sub-contract.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_contract<T>(
        &self,
        key: ContractKey,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ContractValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.contract_values(Lookup::Logical(key), Retention::Details, cancel, |query| {
            inspect(ContractValues::from_query(query))
        })
    }

    /// Supplies summaries owned by selected physical Generators without assessing dependencies.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_contract_summaries<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ContractSummaryValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.contract_values(
            Lookup::Owners(selection),
            Retention::Summaries,
            cancel,
            |query| inspect(ContractSummaryValues::from_query(query)),
        )
    }

    /// Supplies summary values for a logical parent or sub-contract.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_contract_summary<T>(
        &self,
        key: ContractKey,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ContractSummaryValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.contract_values(
            Lookup::Logical(key),
            Retention::Summaries,
            cancel,
            |query| inspect(ContractSummaryValues::from_query(query)),
        )
    }

    /// Supplies summary values and the winning rows' Ship encounters in one query.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_contract_summaries_and_ship_spawns<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ContractSummaryValuesWithShipSpawns<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.contract_values(
            Lookup::Owners(selection),
            Retention::SummariesWithShipSpawns,
            cancel,
            |mut query| {
                inspect(ContractSummaryValuesWithShipSpawns {
                    encounters: ShipEncounters::take(&mut query),
                    summaries: ContractSummaryValues::from_query(query),
                })
            },
        )
    }

    fn contract_values<T>(
        &self,
        selection: Lookup,
        retention: Retention,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(QueryOutput<'_>) -> T,
    ) -> Result<T, CatalogError> {
        let request = QueryRequest {
            selection,
            retention,
        };
        request.read(self.parsed, EvidenceMode::ValuesOnly, cancel, |query, _| {
            catalog_query_session::checkpoint(cancel)?;
            Ok(inspect(query))
        })
    }
}
