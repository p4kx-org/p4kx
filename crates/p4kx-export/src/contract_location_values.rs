// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Build, CancelToken, EvidenceStatus};

use super::{ContractLocationBatch, ContractLocationSelection, ContractLocationVisitSummary, read};
use crate::catalog_queries::{DatasetAvailability, LocationQuery, ValueSelection, ValuesOnly};
use crate::guid_text::CatalogGuid;
use crate::{CatalogError, CatalogReadFailure};

/// One occurrence of a normalized query in a physical mission Record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ContractLocationValueOccurrence {
    /// Original depth-first value ordinal within the owner.
    pub value_ordinal: u64,
    /// The calculated content GUID without an origin assessment.
    pub query_guid: CatalogGuid,
}

/// Location-query content and observed read failures without field assessments.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct ContractLocationValues<'source> {
    /// Archive Build, when available.
    pub build: Option<Build>,
    /// Presence of the requested owner families in the schema.
    pub availability: DatasetAvailability,
    /// Requested physical Record index.
    pub record_index: u32,
    /// GUID of the admitted owner, including owners with no query.
    pub owner_guid: Option<CatalogGuid>,
    /// Distinct normalized rows in content GUID order.
    pub rows: Vec<LocationQuery>,
    /// Matching declarations in physical order, including duplicates.
    pub occurrences: Vec<ContractLocationValueOccurrence>,
    /// Physical selection failures and exclusions.
    pub selection: ValueSelection,
    /// Errors encountered decoding location properties or their tags.
    pub failures: Vec<CatalogReadFailure<'source>>,
    /// Whether a reference in this owner required the tag ancestry survey.
    pub tag_ancestry_surveyed: bool,
    /// Field and dependency assessment status.
    pub evidence: EvidenceStatus,
}

/// Delivery totals for a completed location visit without optional assessments.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct ContractLocationValueSummary {
    /// Build, availability and delivery counts across all selections.
    pub counts: ContractLocationVisitSummary,
    /// Assessment status, including when no owner was visited.
    pub evidence: EvidenceStatus,
}

impl ValuesOnly<'_, '_> {
    /// Supplies a mission owner's location queries without assessing field origins or dependencies.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn with_contract_location_queries<T>(
        &self,
        selection: ContractLocationSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ContractLocationValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let values = read::selected::<ContractLocationValues<'_>>(
                archive, entry, forge, selection, cancel,
            )?;
            Ok(inspect(values))
        })
    }

    /// Visits selected owners in order, sharing a lazy tag survey without field assessments.
    /// Publish staged results after the complete visit succeeds.
    ///
    /// # Errors
    /// Returns input, Archive change, cancellation or visitor errors.
    pub fn visit_contract_location_queries<E: From<CatalogError>>(
        &self,
        batch: ContractLocationBatch<'_>,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&ContractLocationValues<'_>) -> Result<(), E>,
    ) -> Result<ContractLocationValueSummary, E> {
        let counts = self
            .parsed
            .project_fallible(cancel, |archive, entry, forge| {
                read::visit::<ContractLocationValues<'_>, E>(
                    self.parsed,
                    archive,
                    entry,
                    forge,
                    batch,
                    cancel,
                    visit,
                )
            })?;
        Ok(ContractLocationValueSummary {
            counts,
            evidence: EvidenceStatus::Unassessed,
        })
    }
}
