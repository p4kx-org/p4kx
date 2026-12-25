// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Scoped original Template owners and their canonical contextual projections.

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
use crate::catalog_query_session::{CatalogQuerySession, ParsedCatalogQueries, checkpoint};
use crate::catalog_table::DatasetAvailability;
use crate::catalog_text_contract::{CanonicalText, GameTextRef};
use crate::template_canonical_read::{self, CanonicalTemplate};
use crate::{CatalogError, CatalogReadFailure, Kind};

pub use super::{EntitySpawnPool, LocationQuery, PublishedNpcPool, ShipSpawnPool};
pub use crate::template_context_value::{LocalizationMeaning, TemplateLocalization};
pub use crate::template_definition::TemplateDefinition;
pub use crate::template_projection::{
    TemplateObjectiveProjection, TemplateProjection, TemplateTagInterpretation,
    TemplateTagProjection,
};
pub use crate::template_source_refs::PhysicalTemplateRef;

/// Canonical context associated with the queried Template Records.
#[non_exhaustive]
pub struct ContractTemplateContextSnapshot<'source> {
    /// The installed Archive Build, when known.
    pub build: Option<Build>,
    /// Availability of the declared Template source family.
    pub availability: DatasetAvailability,
    /// Canonical contextual rows for the selected Template owners.
    pub rows: Vec<TemplateProjection<'source>>,
    /// Original source arenas that contextual row links name.
    pub owners: Vec<TemplateDefinition<'source>>,
    /// Distinct ship spawn descriptions from the selected Templates, in content ID order.
    pub ship_spawns: Vec<ShipSpawnPool>,
    /// Distinct NPC spawn descriptions from the selected Templates, with protected name links.
    pub npc_spawns: Vec<PublishedNpcPool>,
    /// Distinct entity spawn descriptions from the selected Templates, in content ID order.
    pub entity_spawns: Vec<EntitySpawnPool>,
    /// Distinct location queries from the selected Templates, in content ID order.
    pub location_queries: Vec<LocationQuery>,
    /// Protected text rows registered by the selected inputs.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Requested locales actually read for these owners.
    pub available_languages: Vec<Language>,
    /// Decoding and parsing notes for the locale inputs.
    pub localization_notes: Vec<LocalizationNote>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Physical selection, read omissions, and incomplete contextual fields.
    pub coverage: CatalogRecordCoverage,
    /// Read failures for contextual fields retained on a selected owner.
    pub contextual_failures: Vec<CatalogReadFailure<'source>>,
    /// Whether the selected context required a Tag ancestry survey.
    pub tag_ancestry_surveyed: bool,
    /// Tag source failures, when a selected context required an ancestry survey.
    pub tag_failures: Vec<CatalogReadFailure<'source>>,
}

/// Selected Template context values with unassessed origins and dependencies.
pub type ContractTemplateContextValues<'source> =
    MissionContextValues<'source, TemplateProjection<'source>, TemplateDefinition<'source>>;

impl<'source> ContractTemplateContextSnapshot<'source> {
    /// Resolves a contextual row's physical owner and original source arena.
    #[must_use]
    pub fn owner(&self, reference: &PhysicalTemplateRef) -> Option<&TemplateDefinition<'source>> {
        owner(&self.owners, reference)
    }
}

impl<'source> ContractTemplateContextValues<'source> {
    /// Resolves a contextual row's physical owner and original source arena.
    #[must_use]
    pub fn owner(&self, reference: &PhysicalTemplateRef) -> Option<&TemplateDefinition<'source>> {
        owner(&self.owners, reference)
    }
}

fn owner<'read, 'source>(
    owners: &'read [TemplateDefinition<'source>],
    reference: &PhysicalTemplateRef,
) -> Option<&'read TemplateDefinition<'source>> {
    owners.iter().find(|owner| {
        owner.input_ref() == reference.input_ref()
            && owner.header().record_index().value() == Some(&reference.record_index())
    })
}

/// Supplies canonical Template context and returns recoverable read omissions in coverage.
///
/// # Errors
/// Returns Archive, accounting, source evidence or cancellation errors.
pub fn with_contract_template_context<T>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(ContractTemplateContextSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, languages, cancel)?
        .with_contract_template_context(selection, cancel, inspect)
}

/// Supplies canonical context using this Archive's already decoded DataForge Entry.
///
/// # Errors
/// Returns query errors or an origin mismatch for a foreign Entry.
pub fn with_contract_template_context_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(ContractTemplateContextSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(archive, entry, languages, cancel)?
        .with_contract_template_context(selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies canonical Template context through this Archive session.
    ///
    /// # Errors
    /// Returns the errors of [`with_contract_template_context`].
    pub fn with_contract_template_context<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ContractTemplateContextSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_contract_template_context(selection, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies canonical Template context through this parsed DataForge view.
    ///
    /// # Errors
    /// Returns the errors of [`with_contract_template_context`].
    pub fn with_contract_template_context<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ContractTemplateContextSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        mission_context::project(
            self,
            Kind::ContractTemplates,
            selection,
            cancel,
            EvidenceMode::Checked,
            |inputs| {
                let context = read(inputs)?;
                let source_inventory = context.uses.finish_with(|| checkpoint(cancel))?;
                checkpoint(cancel)?;
                Ok(inspect(ContractTemplateContextSnapshot {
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
                    tag_ancestry_surveyed: context.tag_ancestry_surveyed,
                    tag_failures: context.tag_failures,
                }))
            },
        )
    }
}

impl ValuesOnly<'_, '_> {
    /// Supplies Template contexts and original owners without source or completeness assessment.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_contract_template_context<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ContractTemplateContextValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        mission_context::project(
            self.parsed,
            Kind::ContractTemplates,
            selection,
            cancel,
            EvidenceMode::ValuesOnly,
            |inputs| {
                let context = read(inputs)?;
                Ok(inspect(context.values(Vec::new())))
            },
        )
    }
}

fn read(
    inputs: Inputs<'_>,
) -> Result<Read<'_, TemplateProjection<'_>, TemplateDefinition<'_>>, CatalogError> {
    let cancel = inputs.cancel;
    inputs.read(|selected, projection, tags, Owner { record, tree }| {
        let input = projection.original();
        let CanonicalTemplate {
            definition,
            projection: row,
            pools,
            ledger,
            failures,
            ..
        } = template_canonical_read::read(
            projection,
            tags,
            &record,
            &tree,
            cancel,
            &selected.unknowns,
        )?;
        selected.owners.push(definition);
        Ok(selected.append(input, row, pools, &ledger, failures))
    })
}
