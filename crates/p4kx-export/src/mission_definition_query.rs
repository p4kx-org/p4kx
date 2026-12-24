// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective access to authored mission definitions.

use p4kx_extraction::{
    Archive, Build, CancelToken, DataForgeEntry, EvidenceMode, EvidenceStatus, Language,
    LocalizationNote, SourceInventory, SourceUses,
};

use self::read::{DefinitionPlan, DefinitionRows};
use super::values_only;
use super::{
    CatalogLanguageSelection, CatalogRecordCoverage, CatalogRecordSelection, ValueSelection,
    ValuesOnly,
};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_query_session::{self, CatalogQuerySession, ParsedCatalogQueries};
use crate::catalog_table::DatasetAvailability;
use crate::catalog_text_contract::{CanonicalText, GameTextRef};
use crate::catalog_v3::mission_scenario_definition;
use crate::catalog_v3::mission_sources::{item_definition, module_declaration};
use crate::{CatalogError, Kind};

pub use crate::broker_definition::BrokerDefinition;
pub use crate::catalog_v3::mission_sources::module_property::{
    ModuleMissionProperty, ModuleMissionPropertyValue,
};
pub use crate::template_configuration::{MissionFlowRef, MissionPropertyRef};
pub use crate::template_definition::TemplateDefinition;
#[path = "mission_owner_definition_query.rs"]
mod owner_definitions;
#[path = "mission_definition_read.rs"]
mod read;
pub(super) use owner_definitions::{admits, plan as owner_plan, read_owners};
#[path = "mission_owner_definition_visit.rs"]
pub mod owner_visit;

pub use item_definition::{MissionItemDefinition, MissionStringVariant, MissionStringVariants};
pub use mission_scenario_definition::MissionScenarioDefinition;
pub use module_declaration::{
    AcquiringStrategy, MissionModuleDeclaration, ModuleLocationEntities, ModuleSpawnedEntities,
    ModuleType, ModuleVariable,
};

/// An authored mission definition family.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum MissionDefinitionFamily {
    /// Declared `MissionScenario` Records.
    Scenarios,
    /// Declared `ModuleDeclaration` Records.
    Modules,
    /// Declared `MissionItem` Records.
    Items,
    /// Declared `ContractTemplate` Records.
    ContractTemplates,
    /// Declared `MissionBrokerEntry` Records.
    MissionBrokerEntries,
}

impl MissionDefinitionFamily {
    const fn kind(self) -> Kind {
        match self {
            Self::Scenarios => Kind::MissionScenarios,
            Self::Modules => Kind::MissionModuleDeclarations,
            Self::Items => Kind::MissionItems,
            Self::ContractTemplates => Kind::ContractTemplates,
            Self::MissionBrokerEntries => Kind::MissionBrokerEntries,
        }
    }
}

/// The family and physical Record selection for a mission definition query.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct MissionDefinitionSelection {
    /// Original definition family to read.
    pub family: MissionDefinitionFamily,
    /// Physical owner selection within the chosen family.
    /// For Templates and Brokers, `All` and `Guid` use canonical admission and an exact `RecordIndex`
    /// also admits an in-scope development leftover.
    pub records: CatalogRecordSelection,
}

impl MissionDefinitionSelection {
    /// Selects Records in one authored family.
    #[must_use]
    pub const fn new(family: MissionDefinitionFamily, records: CatalogRecordSelection) -> Self {
        Self { family, records }
    }
}

/// The selected canonical definitions in GUID and physical Record order.
#[derive(Debug)]
#[non_exhaustive]
pub enum MissionDefinitionRows<'source> {
    /// Selected physical scenario definitions.
    Scenarios(Vec<MissionScenarioDefinition<'source>>),
    /// Selected physical module declarations.
    Modules(Vec<MissionModuleDeclaration<'source>>),
    /// Selected physical mission item definitions.
    Items(Vec<MissionItemDefinition<'source>>),
    /// Selected physical Contract Template definitions.
    ContractTemplates(Vec<TemplateDefinition<'source>>),
    /// Selected physical Mission Broker Entry definitions.
    MissionBrokerEntries(Vec<BrokerDefinition<'source>>),
}

/// Selected mission definitions and the original evidence referenced by those rows.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct MissionDefinitionSnapshot<'source> {
    /// The installed Archive Build, when known.
    pub build: Option<Build>,
    /// Availability of the selected physical family.
    pub availability: DatasetAvailability,
    /// Selected canonical definitions.
    pub rows: MissionDefinitionRows<'source>,
    /// Protected text rows referenced by selected definitions.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Locales requested by the query session.
    pub requested_languages: Vec<Language>,
    /// Available locales whose Entries were read for this selection.
    pub available_languages: Vec<Language>,
    /// Decoding and parsing notes from the localization inputs.
    pub localization_notes: Vec<LocalizationNote>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Coverage of physical Record selection, reads and fields.
    pub coverage: CatalogRecordCoverage,
}

impl<'source> MissionDefinitionSnapshot<'source> {
    /// Resolves a protected text among the rows referenced by these definitions.
    #[must_use]
    pub fn game_text(
        &self,
        reference: &GameTextRef,
    ) -> Option<&CanonicalText<'source, GameTextRef>> {
        values_only::game_text(&self.game_texts, reference)
    }
}

/// Supplies one selected mission definition family by physical Record identity.
/// Publish consumer-owned changes after the query returns successfully.
///
/// # Errors
/// Returns Archive, accounting, source-evidence or cancellation errors.
pub fn with_mission_definitions<T>(
    archive: &Archive,
    selection: MissionDefinitionSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(MissionDefinitionSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, languages, cancel)?
        .with_mission_definitions(selection, cancel, inspect)
}

/// Supplies mission definitions for a decoded DataForge Entry of the same Archive.
///
/// # Errors
/// Returns query errors or an origin mismatch for a foreign Entry.
pub fn with_mission_definitions_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: MissionDefinitionSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(MissionDefinitionSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(archive, entry, languages, cancel)?
        .with_mission_definitions(selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies selected mission definitions through the Archive session.
    ///
    /// # Errors
    /// Returns the errors of [`with_mission_definitions`].
    pub fn with_mission_definitions<T>(
        &self,
        selection: MissionDefinitionSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(MissionDefinitionSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_mission_definitions(selection, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies selected mission definitions through the parsed DataForge view.
    ///
    /// # Errors
    /// Returns the errors of [`with_mission_definitions`].
    pub fn with_mission_definitions<T>(
        &self,
        selection: MissionDefinitionSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(MissionDefinitionSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        project(
            self,
            selection,
            cancel,
            EvidenceMode::Checked,
            |batch, uses| {
                let source_inventory =
                    uses.finish_with(|| catalog_query_session::checkpoint(cancel))?;
                catalog_query_session::checkpoint(cancel)?;
                Ok(inspect(MissionDefinitionSnapshot {
                    build: batch.build,
                    availability: batch.definitions.availability,
                    rows: batch.definitions.rows,
                    game_texts: batch.game_texts,
                    requested_languages: batch.requested_languages,
                    available_languages: batch.available_languages,
                    localization_notes: batch.localization_notes,
                    source_inventory,
                    coverage: batch.definitions.coverage,
                }))
            },
        )
    }
}

/// Authored definitions and protected texts without field origins or dependency assessment.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct MissionDefinitionValues<'source> {
    /// The installed Archive Build, when known.
    pub build: Option<Build>,
    /// Availability of the selected family.
    pub availability: DatasetAvailability,
    /// Canonical definitions in GUID and physical Record order.
    pub rows: MissionDefinitionRows<'source>,
    /// Protected texts referenced by the selected definitions.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Locales requested by this session.
    pub requested_languages: Vec<Language>,
    /// Locales read for this selection.
    pub available_languages: Vec<Language>,
    /// Decoding and parsing notes from the selected locales.
    pub localization_notes: Vec<LocalizationNote>,
    /// Physical selection failures and exclusions.
    pub selection: ValueSelection,
    /// Field origins and dependencies remain unassessed.
    pub evidence: EvidenceStatus,
}

impl<'source> MissionDefinitionValues<'source> {
    /// Resolves a protected text among the selected definitions.
    #[must_use]
    pub fn game_text(
        &self,
        reference: &GameTextRef,
    ) -> Option<&CanonicalText<'source, GameTextRef>> {
        values_only::game_text(&self.game_texts, reference)
    }
}

impl ValuesOnly<'_, '_> {
    /// Supplies authored mission definitions and their texts without field evidence.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_mission_definitions<T>(
        &self,
        selection: MissionDefinitionSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(MissionDefinitionValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        project(
            self.parsed,
            selection,
            cancel,
            EvidenceMode::ValuesOnly,
            |batch, _| {
                catalog_query_session::checkpoint(cancel)?;
                Ok(inspect(MissionDefinitionValues {
                    build: batch.build,
                    availability: batch.definitions.availability,
                    rows: batch.definitions.rows,
                    game_texts: batch.game_texts,
                    requested_languages: batch.requested_languages,
                    available_languages: batch.available_languages,
                    localization_notes: batch.localization_notes,
                    selection: ValueSelection::physical(batch.definitions.coverage),
                    evidence: EvidenceStatus::Unassessed,
                }))
            },
        )
    }
}

struct DefinitionBatch<'source> {
    build: Option<Build>,
    definitions: DefinitionRows<'source>,
    game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    requested_languages: Vec<Language>,
    available_languages: Vec<Language>,
    localization_notes: Vec<LocalizationNote>,
}

fn project<T>(
    parsed: &ParsedCatalogQueries<'_>,
    selection: MissionDefinitionSelection,
    cancel: Option<&CancelToken>,
    mode: EvidenceMode,
    finish: impl FnOnce(DefinitionBatch<'_>, &SourceUses) -> Result<T, CatalogError>,
) -> Result<T, CatalogError> {
    parsed.project(cancel, |archive, entry, forge| {
        let kind = selection.family.kind();
        let plan = DefinitionPlan::select(forge, selection, cancel)?;
        let requested_languages = parsed.languages();
        let languages = match &plan {
            DefinitionPlan::Items(plan) if !plan.owners.is_empty() => requested_languages,
            _ => &[],
        };
        catalog_query_session::checkpoint(cancel)?;
        let localized = entry.localization(archive, languages)?;
        let sources = localized.sources();
        catalog_query_session::checkpoint(cancel)?;
        let origins = values_only::origins(mode, archive, entry, sources)?;
        let input = OriginalCatalogInput::new(forge, &origins);
        let texts = localized.parse()?;
        let registry = CatalogTextRegistry::default();
        let projection = CatalogProjection::new(&texts, &input, &registry).for_kind(kind);
        let definitions = read::read_rows(plan, forge, &projection, cancel)?;
        let text_rows = projection.finish_rows()?;
        let available_languages = languages
            .iter()
            .copied()
            .filter(|language| sources.entry(*language).is_some())
            .collect();
        finish(
            DefinitionBatch {
                build: archive.build().cloned(),
                definitions,
                game_texts: text_rows.game_texts,
                requested_languages: requested_languages.to_vec(),
                available_languages,
                localization_notes: texts.into_notes(),
            },
            &origins.uses,
        )
    })
}

#[cfg(test)]
#[path = "mission_definition_value_tests.rs"]
mod tests;
