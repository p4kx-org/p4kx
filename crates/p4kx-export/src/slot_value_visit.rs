// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Values-only slot visits retain selection diagnostics and skip dependency attribution.

use std::num::NonZeroUsize;

use p4kx_assembly::{EntityNode, LoadoutError};
use p4kx_extraction::{CancelToken, EvidenceStatus, Guid};

use super::read::{Query, ResolverInputs};
use super::visit::parallel;
use super::{LoadoutOwnerKind, LoadoutOwnerSelection, roots, scope};
use crate::CatalogError;
use crate::catalog_queries::slot_owner::Slot;
use crate::catalog_queries::slot_values::{self, SlotReadIssues};
use crate::catalog_queries::{CatalogRecordCoverage, ValuesOnly};
use crate::loadout::resolution::{self, Wanted};

/// An admitted physical owner without provenance or a dependency assessment.
#[derive(Debug)]
#[non_exhaustive]
pub struct SlotValueOwner<'owner> {
    /// Physical Record position within the current Build.
    pub record_index: u32,
    /// Original Ship or Item GUID.
    pub entity_guid: Guid,
    /// Category of the selected Record.
    pub entity_kind: LoadoutOwnerKind,
    /// No row yields `None`. A resolved row without ports yields an empty slice.
    pub slots: Option<&'owner [Slot<'owner>]>,
    /// Error resolving the root, if any. Child dependencies are unassessed.
    pub resolution_error: Option<&'owner LoadoutError>,
    /// Problems seen during resolution, or none if the root failed.
    /// Zero reported issues does not certify complete dependencies.
    pub observed_issues: Option<SlotReadIssues>,
    /// Field origins and dependency coverage are unassessed even if the root failed.
    pub evidence: EvidenceStatus,
}

/// Physical selection and delivery counts without a dependency assessment.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct SlotValueSummary {
    /// Admitted physical owners, including failed resolutions.
    pub owner_count: usize,
    /// Owners with a resolved row.
    pub row_count: usize,
    /// Selection diagnostics only. This does not cover dependencies.
    pub selection: CatalogRecordCoverage,
    /// Requested physical indices absent from this Build.
    pub missing_record_indices: Vec<u32>,
    /// Physical indices of failed root resolutions in delivery order.
    pub failed_roots: Vec<u32>,
    /// Successfully resolved owners with at least one reported issue.
    pub owners_with_issues: usize,
    /// Field origins and dependency coverage are unassessed even for an empty selection.
    pub evidence: EvidenceStatus,
}

#[cfg(test)]
#[path = "slot_value_visit_tests.rs"]
mod tests;

impl ValuesOnly<'_, '_> {
    /// Visits resolved slot values without collecting field origins or checking dependencies.
    ///
    /// The caller receives owners in catalog order. Read-ahead is bounded by the
    /// requested window and 32 owners. Unresolved children may leave missing values.
    ///
    /// # Errors
    /// Returns input, Archive-change, cancellation or visitor errors.
    pub fn visit_slot_owners_parallel<E: From<CatalogError>>(
        &self,
        selection: LoadoutOwnerSelection<'_>,
        window: NonZeroUsize,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&SlotValueOwner<'_>) -> Result<(), E>,
    ) -> Result<SlotValueSummary, E> {
        self.visit_slots(selection, window, NonZeroUsize::MIN, cancel, visit)
    }

    /// Surveys Item declarations in parallel before resolving slot values without evidence.
    /// Both stages respect the window. The survey uses up to eight workers.
    /// Callbacks stay on the caller in catalog order.
    ///
    /// # Errors
    /// Returns input, Archive-change, cancellation or visitor errors.
    pub fn visit_slot_owners_with_parallel_survey<E: From<CatalogError>>(
        &self,
        selection: LoadoutOwnerSelection<'_>,
        window: NonZeroUsize,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&SlotValueOwner<'_>) -> Result<(), E>,
    ) -> Result<SlotValueSummary, E> {
        self.visit_slots(selection, window, window, cancel, visit)
    }

    fn visit_slots<E: From<CatalogError>>(
        &self,
        selection: LoadoutOwnerSelection<'_>,
        window: NonZeroUsize,
        survey: NonZeroUsize,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&SlotValueOwner<'_>) -> Result<(), E>,
    ) -> Result<SlotValueSummary, E> {
        self.parsed
            .project_fallible(cancel, |archive, entry, forge| {
                let query = Query {
                    archive,
                    entry,
                    forge,
                    cancel,
                };
                read(&query, selection, window, survey, visit)
            })
    }
}

fn read<E: From<CatalogError>>(
    query: &Query<'_>,
    selection: LoadoutOwnerSelection<'_>,
    window: NonZeroUsize,
    survey: NonZeroUsize,
    mut visit: impl FnMut(&SlotValueOwner<'_>) -> Result<(), E>,
) -> Result<SlotValueSummary, E> {
    let (selected, records) = roots::value_scope(query, selection, survey)?;
    let scope::VisitScope {
        owners: scope::Scope { wanted, coverage },
        missing_record_indices,
    } = selected;
    let mut summary = SlotValueSummary {
        owner_count: wanted.len(),
        row_count: 0,
        selection: coverage,
        missing_record_indices,
        failed_roots: Vec::new(),
        owners_with_issues: 0,
        evidence: EvidenceStatus::Unassessed,
    };
    if wanted.is_empty() {
        return Ok(summary);
    }
    let inputs = ResolverInputs::new_with_caches(query.archive, query.forge, records);
    let ordered = resolution::in_catalog_order(wanted.into_iter()).map(|(_, want)| want);
    parallel::ordered_windows(
        query,
        #[cfg(feature = "verification")]
        &inputs,
        ordered,
        window,
        |want| inputs.resolve_values(want, query.cancel),
        |want, result| summary.deliver(want, &result, query.cancel, &mut visit),
        #[cfg(feature = "verification")]
        None,
    )?;
    Ok(summary)
}

impl SlotValueSummary {
    fn deliver<E: From<CatalogError>>(
        &mut self,
        want: Wanted,
        result: &Result<EntityNode, LoadoutError>,
        cancel: Option<&CancelToken>,
        visit: &mut impl FnMut(&SlotValueOwner<'_>) -> Result<(), E>,
    ) -> Result<(), E> {
        let owner = SlotValueOwner {
            record_index: want.record_index,
            entity_guid: want.guid.get(),
            entity_kind: want.kind,
            slots: None,
            resolution_error: result.as_ref().err(),
            observed_issues: None,
            evidence: EvidenceStatus::Unassessed,
        };
        let Ok(node) = result else {
            self.failed_roots.push(want.record_index);
            return visit(&owner);
        };
        let present = want.kind != LoadoutOwnerKind::Item || !node.ports().is_empty();
        self.row_count += usize::from(present);
        slot_values::with_slots(node, cancel, |slots, issues| {
            self.owners_with_issues += usize::from(issues.any());
            visit(&SlotValueOwner {
                slots: present.then_some(slots),
                observed_issues: Some(issues),
                ..owner
            })
        })
    }
}
