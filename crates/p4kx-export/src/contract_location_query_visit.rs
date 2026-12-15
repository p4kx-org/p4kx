// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, Build, CancelToken, DataForgeEntry};

use super::{
    CatalogLanguageSelection, CatalogQuerySession, ContractLocationSelection,
    ContractLocationSnapshot, DatasetAvailability, ParsedCatalogQueries, read,
};
use crate::CatalogError;

/// Physical mission owners to visit without loading a complete contract projection.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum ContractLocationBatch<'a> {
    /// All direct owners, including development leftovers and possible unreadable headers,
    /// in physical Record order.
    All,
    /// Catalog-admitted Contract Templates and possible unreadable headers in Record order.
    CatalogTemplates,
    /// One callback per selection in caller order, including repeated and missing owners.
    Selected(&'a [ContractLocationSelection]),
}

/// Totals for a completed visit, counting repeated requests separately.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct ContractLocationVisitSummary {
    /// Archive Build, when available.
    pub build: Option<Build>,
    /// Source-family availability even when the selection is empty.
    pub availability: DatasetAvailability,
    /// Number of owner snapshots delivered, including empty results.
    pub owner_count: usize,
    /// Sum of distinct content rows within each snapshot.
    pub row_count: usize,
    /// Number of selected physical occurrences across all snapshots.
    pub occurrence_count: usize,
    /// Number of snapshots requiring the shared tag ancestry survey.
    pub tag_demand_count: usize,
}

/// Visits location queries in selection order using at most one lazy tag survey.
///
/// Inspect coverage and failures on each snapshot. Publish consumer changes only
/// after the visit returns successfully.
///
/// # Errors
/// Returns Archive, source evidence, cancellation or visitor errors.
pub fn visit_contract_location_queries<E: From<CatalogError>>(
    archive: &Archive,
    batch: ContractLocationBatch<'_>,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(&ContractLocationSnapshot<'_>) -> Result<(), E>,
) -> Result<ContractLocationVisitSummary, E> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .visit_contract_location_queries(batch, cancel, visit)
}

/// Visits location queries using an already decoded Entry of this Archive.
///
/// # Errors
/// Returns the errors of [`visit_contract_location_queries`] or a foreign Entry error.
pub fn visit_contract_location_queries_from<E: From<CatalogError>>(
    archive: &Archive,
    entry: &DataForgeEntry,
    batch: ContractLocationBatch<'_>,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(&ContractLocationSnapshot<'_>) -> Result<(), E>,
) -> Result<ContractLocationVisitSummary, E> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .visit_contract_location_queries(batch, cancel, visit)
}

impl CatalogQuerySession<'_> {
    /// Visits location queries using this session's decoded Entry.
    ///
    /// # Errors
    /// Returns the errors of [`visit_contract_location_queries`].
    pub fn visit_contract_location_queries<E: From<CatalogError>>(
        &self,
        batch: ContractLocationBatch<'_>,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&ContractLocationSnapshot<'_>) -> Result<(), E>,
    ) -> Result<ContractLocationVisitSummary, E> {
        self.parsed(cancel)?
            .visit_contract_location_queries(batch, cancel, visit)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Visits location queries using this parsed DataForge.
    ///
    /// # Errors
    /// Returns the errors of [`visit_contract_location_queries`].
    pub fn visit_contract_location_queries<E: From<CatalogError>>(
        &self,
        batch: ContractLocationBatch<'_>,
        cancel: Option<&CancelToken>,
        mut visit: impl FnMut(&ContractLocationSnapshot<'_>) -> Result<(), E>,
    ) -> Result<ContractLocationVisitSummary, E> {
        self.project_fallible(cancel, |archive, entry, forge| {
            read::visit(archive, entry, forge, batch, cancel, |row| {
                self.check_archive()?;
                visit(row)?;
                self.check_archive()?;
                Ok(())
            })
        })
    }
}
