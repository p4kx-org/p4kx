// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_extraction::{Build, CancelToken, EvidenceMode, EvidenceStatus, Filter};

use super::{Plan, ShipStoreSlug, StoreSlugs};
use crate::catalog_queries::{CatalogRecordSelection, ValueSelection, ValuesOnly};
use crate::{CatalogError, StoreSlugSummary, catalog_query_session, record_fields};

/// Curated Store slugs and physical selection diagnostics without Ship dependency checks.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct ShipStoreSlugValues<'read> {
    /// Build identified when the Archive was opened, when available.
    pub build: Option<&'read Build>,
    /// Mapping rows in slug order.
    pub rows: &'read [ShipStoreSlug<'read>],
    /// Mapping counts and stale targets for this selection.
    pub summary: &'read StoreSlugSummary,
    /// Catalog filter or none for an unfiltered request.
    pub filter: Option<&'read str>,
    /// Physical selection diagnostics for the requested Ship candidates.
    pub selection: ValueSelection,
    /// Ship dependencies are unassessed even when no mapping resolves.
    pub evidence: EvidenceStatus,
}

impl ValuesOnly<'_, '_> {
    /// Resolves curated Store slugs without projecting Ship dependencies or field origins.
    ///
    /// # Errors
    /// Returns mapping, Archive-change, source or cancellation errors.
    pub fn with_ship_store_slugs<T>(
        &self,
        filter: Option<&Filter>,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ShipStoreSlugValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        catalog_query_session::checkpoint(cancel)?;
        self.with_store_mapping(&StoreSlugs::embedded()?, filter, cancel, inspect)
    }

    pub(super) fn with_store_mapping<T>(
        &self,
        mapping: &StoreSlugs,
        filter: Option<&Filter>,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ShipStoreSlugValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed.project(cancel, |archive, _, forge| {
            let guids = mapping.ship_guids(filter.is_some());
            let mut identities = HashSet::new();
            let coverage = Plan::visit_with::<CatalogError>(
                forge,
                CatalogRecordSelection::All,
                cancel,
                None,
                |record, _, coverage| Ok(super::selected(record, &guids, filter, coverage)),
                |owner, _| {
                    identities.insert((owner.tree.guid(), record_fields::class_name(&owner.tree)));
                    Ok(())
                },
            )?;
            catalog_query_session::checkpoint(cancel)?;
            let resolved =
                mapping.resolve_classes(&identities, filter.is_some(), EvidenceMode::ValuesOnly);
            catalog_query_session::checkpoint(cancel)?;
            Ok(inspect(ShipStoreSlugValues {
                build: archive.build(),
                rows: &resolved.exported,
                summary: &resolved.summary,
                filter: filter.map(Filter::as_str),
                selection: ValueSelection::physical(coverage),
                evidence: EvidenceStatus::Unassessed,
            }))
        })
    }
}
