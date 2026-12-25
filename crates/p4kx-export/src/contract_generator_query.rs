// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, Build, CancelToken, DataForgeEntry, EvidenceStatus, Language, SourceInventory,
};

use super::{
    CatalogLanguageSelection, CatalogRecordCoverage, CatalogRecordSelection, ValueSelection,
    ValuesOnly,
};
use crate::CatalogError;
use crate::catalog_query_session::{CatalogQuerySession, ParsedCatalogQueries, checkpoint};
use crate::catalog_table::DatasetAvailability;
use crate::mission_generator::GeneratorDefinition;

#[path = "contract_generator_facets_query.rs"]
mod facets;
#[path = "contract_generator_query_notes.rs"]
mod notes;
#[path = "contract_generator_query_read.rs"]
mod read;

pub use facets::{
    ContractBoardAvailability, ContractGeneratorFacetSnapshot, ContractGeneratorFacetValues,
    ContractGeneratorReferences, ContractLocationTagTerm, ContractLocationTags,
    ContractScenarioRequirements, LocalContractGeneratorConfiguration,
    LocalContractGeneratorParams, with_contract_generator_facets,
    with_contract_generator_facets_from,
};
pub use notes::{ContractGeneratorProjectionFailure, ContractGeneratorProjectionNote};

/// Selected physical Generator definitions and their original source evidence.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct ContractGeneratorSnapshot<'source> {
    /// The installed Archive Build, when available.
    pub build: Option<Build>,
    /// Availability of the Generator source family.
    pub availability: DatasetAvailability,
    /// Complete source definitions in original physical Record order.
    pub rows: Vec<GeneratorDefinition<'source>>,
    /// Requested session language policy, independent of this unlocalized source query.
    pub requested_languages: Vec<Language>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Coverage of the selected source owners and their typed field interpretations.
    pub coverage: CatalogRecordCoverage,
    /// Typed field notes retained from the canonical Generator projector.
    pub projection_notes: Vec<ContractGeneratorProjectionNote>,
    /// Failed mission-item interpretations whose complete original source remains present.
    pub projection_failures: Vec<ContractGeneratorProjectionFailure>,
}

/// Supplies selected original Generator definitions to a callback.
/// Publish consumer-owned changes after this function returns successfully.
///
/// # Errors
/// Returns input, source evidence or cancellation errors.
pub fn with_contract_generators<T>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(ContractGeneratorSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, languages, cancel)?
        .with_contract_generators(selection, cancel, inspect)
}

/// Supplies Generator definitions using an already decoded entry of the same Archive.
///
/// # Errors
/// Returns the errors of [`with_contract_generators`] or an origin mismatch for a foreign entry.
pub fn with_contract_generators_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(ContractGeneratorSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(archive, entry, languages, cancel)?
        .with_contract_generators(selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies Generator definitions using this session's original DataForge.
    ///
    /// # Errors
    /// Returns the errors of [`with_contract_generators`].
    pub fn with_contract_generators<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ContractGeneratorSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_contract_generators(selection, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies Generator definitions using this view's parsed DataForge.
    ///
    /// # Errors
    /// Returns the errors of [`with_contract_generators`].
    pub fn with_contract_generators<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ContractGeneratorSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            let origins = entry.records(archive)?;
            let selected = read::read(forge, &origins, selection, cancel)?;
            let source_inventory = origins.uses.finish_with(|| checkpoint(cancel))?;
            checkpoint(cancel)?;
            Ok(inspect(ContractGeneratorSnapshot {
                build: archive.build().cloned(),
                availability: selected.table.availability,
                rows: selected.table.rows,
                requested_languages: self.languages().to_vec(),
                source_inventory,
                coverage: selected.coverage,
                projection_notes: selected.notes,
                projection_failures: selected.failures,
            }))
        })
    }
}

/// Physical Generator definitions and observed interpretation failures without source assessment.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct ContractGeneratorValues<'source> {
    /// Build of the Archive.
    pub build: Option<Build>,
    /// Presence of the Generator declaration.
    pub availability: DatasetAvailability,
    /// Selected definitions in physical Record order.
    pub rows: Vec<GeneratorDefinition<'source>>,
    /// Session language policy without reading localization files.
    pub requested_languages: Vec<Language>,
    /// Physical selection failures.
    pub selection: ValueSelection,
    /// Diagnostics from typed field interpretation.
    pub projection_notes: Vec<ContractGeneratorProjectionNote>,
    /// Mission-item interpretation failures with the original source retained.
    pub projection_failures: Vec<ContractGeneratorProjectionFailure>,
    /// Skipped field origin and dependency checks.
    pub evidence: EvidenceStatus,
}

impl ValuesOnly<'_, '_> {
    /// Supplies selected Generator definitions without assessing field origins or dependencies.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_contract_generators<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ContractGeneratorValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let origins = entry.record_values(archive)?;
            let selected = read::read(forge, &origins, selection, cancel)?;
            checkpoint(cancel)?;
            Ok(inspect(ContractGeneratorValues {
                build: archive.build().cloned(),
                availability: selected.table.availability,
                rows: selected.table.rows,
                requested_languages: self.parsed.languages().to_vec(),
                selection: ValueSelection::physical(selected.coverage),
                projection_notes: selected.notes,
                projection_failures: selected.failures,
                evidence: EvidenceStatus::Unassessed,
            }))
        })
    }
}
