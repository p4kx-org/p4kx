// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, DataForgeEntry};

use super::item_visit::{self, ItemVisitSummary};
use super::loadout_query::{LoadoutVisitSummary, fleet};
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use crate::default_mount_editability::DefaultMountCoverage;
use crate::item::{self, Item};

/// Coverage of selected Items and the complete vehicle scope used for their default mounts.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct ItemWithDefaultMountsVisitSummary {
    /// Selected Item rows, source coverage and marker metadata.
    pub items: ItemVisitSummary,
    /// Vehicle admission, resolution and dependency coverage.
    pub fleet: LoadoutVisitSummary,
    /// Observed vehicle rows, unresolved ports and unbound attachments.
    pub mounts: DefaultMountCoverage,
}

/// Visits selected Items with default placements from all physical vehicle Loadouts.
///
/// Selection limits the returned Items. Every call surveys the fleet and retains observed
/// occurrences, including resolved siblings of unresolved ports. Check both coverage reports
/// before treating zero counts as exhaustive. Use [`super::visit_items`] to skip the survey.
///
/// # Errors
/// Returns input, source-evidence, cancellation or visitor errors.
pub fn visit_items_with_default_mounts<E: From<CatalogError>>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(u32, &Item<'_>) -> Result<(), E>,
) -> Result<ItemWithDefaultMountsVisitSummary, E> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .visit_items_with_default_mounts(selection, cancel, visit)
}

/// Visits Items with default placements using a decoded Entry of the supplied Archive.
///
/// # Errors
/// Returns the errors of [`visit_items_with_default_mounts`] or a source-origin mismatch.
pub fn visit_items_with_default_mounts_from<E: From<CatalogError>>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(u32, &Item<'_>) -> Result<(), E>,
) -> Result<ItemWithDefaultMountsVisitSummary, E> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .visit_items_with_default_mounts(selection, cancel, visit)
}

impl CatalogQuerySession<'_> {
    /// Visits selected Items with fleet placements using the session's decoded Entry.
    ///
    /// # Errors
    /// Returns the errors of [`visit_items_with_default_mounts`].
    pub fn visit_items_with_default_mounts<E: From<CatalogError>>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(u32, &Item<'_>) -> Result<(), E>,
    ) -> Result<ItemWithDefaultMountsVisitSummary, E> {
        self.parsed(cancel)?
            .visit_items_with_default_mounts(selection, cancel, visit)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Visits selected Items with default placements from all vehicles in this parsed DataForge.
    ///
    /// # Errors
    /// Returns the errors of [`visit_items_with_default_mounts`].
    pub fn visit_items_with_default_mounts<E: From<CatalogError>>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(u32, &Item<'_>) -> Result<(), E>,
    ) -> Result<ItemWithDefaultMountsVisitSummary, E> {
        let (items, (fleet, mounts)) = item_visit::visit_selected(
            self,
            selection,
            cancel,
            |query, input, _| {
                let (index, fleet) = fleet::survey(query, input)?;
                let coverage = *index.coverage();
                let observed = item::mount_scope_observed(input.forge(), &coverage, query.cancel)?;
                Ok((observed.then_some(index), (fleet, coverage)))
            },
            visit,
        )?;
        Ok(ItemWithDefaultMountsVisitSummary {
            items,
            fleet,
            mounts,
        })
    }
}
