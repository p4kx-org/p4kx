// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Values-only slot visits retain selection diagnostics and skip dependency attribution.

use std::num::NonZeroUsize;

use p4kx_assembly::{EntityNode, LoadoutError};
use p4kx_extraction::{CancelToken, Guid};

use super::read::{Query, ResolverInputs};
use super::visit::parallel;
use super::{LoadoutOwnerKind, LoadoutOwnerSelection, roots, scope};
use crate::CatalogError;
use crate::catalog_queries::slot_owner::Slot;
use crate::catalog_queries::slot_values;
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
        self.parsed
            .project_fallible(cancel, |archive, entry, forge| {
                let query = Query {
                    archive,
                    entry,
                    forge,
                    cancel,
                };
                read(&query, selection, window, visit)
            })
    }
}

fn read<E: From<CatalogError>>(
    query: &Query<'_>,
    selection: LoadoutOwnerSelection<'_>,
    window: NonZeroUsize,
    mut visit: impl FnMut(&SlotValueOwner<'_>) -> Result<(), E>,
) -> Result<SlotValueSummary, E> {
    let mut records = ResolverInputs::visit_record_cache(query.forge);
    let scope::VisitScope {
        owners: scope::Scope {
            wanted,
            mut coverage,
        },
        missing_record_indices,
    } = roots::admit(query, selection, &mut records, roots::seed_trees(selection))?.selected;
    scope::finish_coverage(&mut coverage);
    let mut summary = SlotValueSummary {
        owner_count: wanted.len(),
        row_count: 0,
        selection: coverage,
        missing_record_indices,
        failed_roots: Vec::new(),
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
        };
        match result {
            Ok(node) if want.kind == LoadoutOwnerKind::Item && node.ports().is_empty() => {
                visit(&owner)
            }
            Ok(node) => {
                self.row_count += 1;
                slot_values::with_slots(node, cancel, |slots| {
                    visit(&SlotValueOwner {
                        slots: Some(slots),
                        ..owner
                    })
                })
            }
            Err(_) => {
                self.failed_roots.push(want.record_index);
                visit(&owner)
            }
        }
    }
}
