// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Scoped original mission Broker owners and their canonical contextual projections.

use p4kx_extraction::{
    Archive, Build, CancelToken, DataForgeEntry, EvidenceMode, Language, LocalizationNote,
    SourceInventory,
};

use super::mission_context::{self, Inputs, Read};
use super::unlocalized_record_query::plan::Owner;
use super::{
    CatalogLanguageSelection, CatalogRecordCoverage, CatalogRecordSelection, MissionContextValues,
    ValuesOnly,
};
use crate::broker_canonical_read::{self, BrokerEmission, Sources};
use crate::catalog_query_session::{CatalogQuerySession, ParsedCatalogQueries, checkpoint};
use crate::catalog_table::DatasetAvailability;
use crate::catalog_text_contract::{CanonicalText, GameTextRef};
use crate::mission_index::BrokerRewardReads;
use crate::{CatalogError, CatalogReadFailure, Kind};

pub use super::{EntitySpawnPool, LocationQuery, PublishedNpcPool, ShipSpawnPool};
pub use crate::broker_definition::BrokerDefinition;
pub use crate::broker_entry::BrokerProjection;
pub use crate::broker_reputation_read::{BrokerReputationAmount, BrokerReputationResult};
pub use crate::mission_flow_owner::MissionFlowOwnerRef;
pub use crate::resource_integer::ResourceInt64;

/// Canonical context associated with the queried mission Broker Records.
#[non_exhaustive]
pub struct MissionBrokerContextSnapshot<'source> {
    /// The installed Archive Build, when known.
    pub build: Option<Build>,
    /// Availability of the declared Broker source family.
    pub availability: DatasetAvailability,
    /// Successfully interpreted canonical contextual rows.
    pub rows: Vec<BrokerProjection<'source>>,
    /// Original owners, including those whose required contextual interpretation failed.
    pub owners: Vec<BrokerDefinition<'source>>,
    /// Distinct ship spawn descriptions from projected Brokers, in content ID order.
    pub ship_spawns: Vec<ShipSpawnPool>,
    /// Distinct NPC spawn descriptions from projected Brokers, with protected name links.
    pub npc_spawns: Vec<PublishedNpcPool>,
    /// Distinct entity spawn descriptions from projected Brokers, in content ID order.
    pub entity_spawns: Vec<EntitySpawnPool>,
    /// Distinct location queries from projected Brokers, in content ID order.
    pub location_queries: Vec<LocationQuery>,
    /// Protected text rows registered while interpreting these owners.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Requested locales actually read for these owners.
    pub available_languages: Vec<Language>,
    /// Decoding and parsing notes for the locale inputs.
    pub localization_notes: Vec<LocalizationNote>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Physical selection, omissions, and incomplete fields.
    pub coverage: CatalogRecordCoverage,
    /// Actual failures while interpreting the selected Broker context.
    pub contextual_failures: Vec<CatalogReadFailure<'source>>,
    /// Actual failures reading the bodies of reached reward Records.
    pub reward_failures: Vec<CatalogReadFailure<'source>>,
    /// Reached reward Records whose decoded fields had projection issues.
    pub incomplete_reward_fields: Vec<u32>,
    /// Whether the selected context required a Tag ancestry survey.
    pub tag_ancestry_surveyed: bool,
    /// Tag source failures from that survey, when it ran.
    pub tag_failures: Vec<CatalogReadFailure<'source>>,
}

/// Selected Broker context values with unassessed origins and dependencies.
pub type MissionBrokerContextValues<'source> =
    MissionContextValues<'source, BrokerProjection<'source>, BrokerDefinition<'source>>;

impl<'source> MissionBrokerContextSnapshot<'source> {
    /// Resolves the physical Broker owner and its original source arena.
    #[must_use]
    pub fn owner(&self, reference: &MissionFlowOwnerRef) -> Option<&BrokerDefinition<'source>> {
        owner(&self.owners, reference)
    }
}

impl<'source> MissionBrokerContextValues<'source> {
    /// Resolves the physical Broker owner and its original source arena.
    #[must_use]
    pub fn owner(&self, reference: &MissionFlowOwnerRef) -> Option<&BrokerDefinition<'source>> {
        owner(&self.owners, reference)
    }
}

fn owner<'read, 'source>(
    owners: &'read [BrokerDefinition<'source>],
    reference: &MissionFlowOwnerRef,
) -> Option<&'read BrokerDefinition<'source>> {
    let MissionFlowOwnerRef::MissionBrokerEntry(reference) = reference else {
        return None;
    };
    owners.iter().find(|owner| {
        owner.input_ref() == reference.input_ref()
            && owner.header().record_index().value() == Some(&reference.record_index())
            && owner.header().guid().value() == Some(&reference.record_guid().get())
    })
}

/// Supplies canonical Broker context and original owners for one physical selection.
///
/// # Errors
/// Returns Archive, accounting, source evidence or cancellation errors.
pub fn with_mission_broker_context<T>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(MissionBrokerContextSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, languages, cancel)?
        .with_mission_broker_context(selection, cancel, inspect)
}

/// Supplies canonical Broker context using an already decoded DataForge Entry.
///
/// # Errors
/// Returns query errors or an origin mismatch for a foreign Entry.
pub fn with_mission_broker_context_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(MissionBrokerContextSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(archive, entry, languages, cancel)?
        .with_mission_broker_context(selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies canonical Broker context through this Archive session.
    ///
    /// # Errors
    /// Returns the errors of [`with_mission_broker_context`].
    pub fn with_mission_broker_context<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(MissionBrokerContextSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_mission_broker_context(selection, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies canonical Broker context through this parsed DataForge view.
    ///
    /// # Errors
    /// Returns the errors of [`with_mission_broker_context`].
    pub fn with_mission_broker_context<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(MissionBrokerContextSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        mission_context::project(
            self,
            Kind::MissionBrokerEntries,
            selection,
            cancel,
            EvidenceMode::Checked,
            |inputs| {
                let BrokerRead {
                    context,
                    reward_failures,
                    incomplete_reward_fields,
                } = read(inputs)?;
                let source_inventory = context.uses.finish_with(|| checkpoint(cancel))?;
                checkpoint(cancel)?;
                Ok(inspect(MissionBrokerContextSnapshot {
                    build: context.build,
                    availability: context.table.availability,
                    rows: context.table.rows,
                    owners: context.owners,
                    ship_spawns: context.pools.ships,
                    npc_spawns: context.pools.npcs,
                    entity_spawns: context.pools.entities,
                    location_queries: context.pools.locations,
                    game_texts: context.game_texts,
                    available_languages: context.available_languages,
                    localization_notes: context.localization_notes,
                    source_inventory,
                    coverage: context.coverage,
                    contextual_failures: context.contextual_failures,
                    reward_failures,
                    incomplete_reward_fields,
                    tag_ancestry_surveyed: context.tag_ancestry_surveyed,
                    tag_failures: context.tag_failures,
                }))
            },
        )
    }
}

impl ValuesOnly<'_, '_> {
    /// Supplies Broker contexts and original owners without source or completeness assessment.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_mission_broker_context<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(MissionBrokerContextValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        mission_context::project(
            self.parsed,
            Kind::MissionBrokerEntries,
            selection,
            cancel,
            EvidenceMode::ValuesOnly,
            |inputs| {
                let BrokerRead {
                    context,
                    reward_failures,
                    ..
                } = read(inputs)?;
                Ok(inspect(context.values(reward_failures)))
            },
        )
    }
}

struct BrokerRead<'source> {
    context: Read<'source, BrokerProjection<'source>, BrokerDefinition<'source>>,
    reward_failures: Vec<CatalogReadFailure<'source>>,
    incomplete_reward_fields: Vec<u32>,
}

fn read<'source>(inputs: Inputs<'source>) -> Result<BrokerRead<'source>, CatalogError> {
    let cancel = inputs.cancel;
    let mut rewards = BrokerRewardReads::new();
    let context = inputs.read(|selected, projection, tags, Owner { record, tree }| {
        let input = projection.original();
        let mut lookup =
            |reference: &crate::catalog_read::original::OriginalReferenceObservation<
                '_,
                '_,
                '_,
                'source,
            >| { rewards.retain(input, reference, cancel) };
        let mut context = Sources {
            projection,
            tags,
            rewards: &mut lookup,
            unknowns: &selected.unknowns,
        };
        let piece = broker_canonical_read::read(&mut context, &record, &tree, cancel)?;
        selected.owners.push(piece.definition);
        match piece.projection {
            Ok(BrokerEmission {
                projection,
                pools,
                ledger,
                failures,
            }) => Ok(selected.append(input, projection, pools, &ledger, failures)),
            Err(failure) => {
                selected.failures.push(failure.failure);
                Ok(input.collects_evidence())
            }
        }
    })?;
    let (reward_failures, incomplete_reward_fields) = rewards.finish();
    Ok(BrokerRead {
        context,
        reward_failures,
        incomplete_reward_fields,
    })
}
