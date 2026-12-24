// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Direct access to the authored location-query content of physical mission Records.

use p4kx_extraction::{
    Archive, Build, CancelToken, DataForgeEntry, Guid, SourceInventory, SourcedValue,
};

use super::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, LocationQuery,
    ParsedCatalogQueries,
};
use crate::catalog_table::DatasetAvailability;
use crate::guid_text::CatalogGuid;
use crate::{CatalogError, CatalogReadFailure};

#[path = "contract_location_query_projection.rs"]
mod projection;
#[path = "contract_location_query_read.rs"]
mod read;
#[path = "contract_location_values.rs"]
mod values;
#[path = "contract_location_query_visit.rs"]
mod visit;
pub use values::{
    ContractLocationValueOccurrence, ContractLocationValueSummary, ContractLocationValues,
};
pub use visit::{
    ContractLocationBatch, ContractLocationVisitSummary, visit_contract_location_queries,
    visit_contract_location_queries_from,
};

/// A physical mission Record and optional normalized location-query content GUID.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct ContractLocationSelection {
    owner: u32,
    content: Option<Guid>,
}

impl ContractLocationSelection {
    /// Selects all location-query declarations of one physical Record.
    #[must_use]
    pub const fn owner(record_index: u32) -> Self {
        Self {
            owner: record_index,
            content: None,
        }
    }

    /// Selects a canonical location-query GUID within its known physical owner.
    #[must_use]
    pub const fn content(record_index: u32, query_guid: Guid) -> Self {
        Self {
            owner: record_index,
            content: Some(query_guid),
        }
    }
}

/// One original occurrence of a canonical query within the selected physical owner.
#[derive(Debug)]
#[non_exhaustive]
pub struct ContractLocationOccurrence {
    /// Original depth-first value ordinal within the physical Record.
    pub value_ordinal: u64,
    /// The calculated content GUID with the effective input markers.
    pub query_guid: SourcedValue<CatalogGuid>,
}

/// The scoped location-query rows, physical occurrences and source coverage.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct ContractLocationSnapshot<'source> {
    /// Archive Build, when available.
    pub build: Option<Build>,
    /// Source-family availability across the installed DataForge.
    pub availability: DatasetAvailability,
    /// Physical Record index requested by the caller.
    pub record_index: u32,
    /// Original GUID of the admitted owner, including a selected owner with no query.
    pub owner_guid: Option<CatalogGuid>,
    /// Distinct canonical rows in content GUID order.
    pub rows: Vec<LocationQuery>,
    /// Physical occurrences of the selected content in source order.
    pub occurrences: Vec<ContractLocationOccurrence>,
    /// Record admission, read and field omissions for the selected owner.
    pub coverage: CatalogRecordCoverage,
    /// Actual failures while decoding selected location content or its tags.
    pub failures: Vec<CatalogReadFailure<'source>>,
    /// Whether an original tag reference required the tag ancestry survey.
    pub tag_ancestry_surveyed: bool,
    /// Empty physical source inventory of the public marker query.
    pub source_inventory: SourceInventory,
}

/// Supplies selected location queries without loading contract rows or localization.
///
/// # Errors
/// Returns Archive, source evidence or cancellation errors.
pub fn with_contract_location_queries<T>(
    archive: &Archive,
    selection: ContractLocationSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(ContractLocationSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .with_contract_location_queries(selection, cancel, inspect)
}

/// Supplies selected location queries using the decoded Entry of the same Archive.
///
/// # Errors
/// Returns the errors of [`with_contract_location_queries`] or a foreign Entry error.
pub fn with_contract_location_queries_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: ContractLocationSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(ContractLocationSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .with_contract_location_queries(selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies a physical mission owner's location-query content.
    ///
    /// # Errors
    /// Returns the errors of [`with_contract_location_queries`].
    pub fn with_contract_location_queries<T>(
        &self,
        selection: ContractLocationSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ContractLocationSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_contract_location_queries(selection, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies a physical mission owner's location-query content using the retained DataForge.
    ///
    /// # Errors
    /// Returns the errors of [`with_contract_location_queries`].
    pub fn with_contract_location_queries<T>(
        &self,
        selection: ContractLocationSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ContractLocationSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            let snapshot = read::selected::<ContractLocationSnapshot<'_>>(
                archive, entry, forge, selection, cancel,
            )?;
            Ok(inspect(snapshot))
        })
    }
}
