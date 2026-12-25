// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_extraction::{
    Archive, Build, CancelToken, DataForge, DataForgeEntry, EvidenceMode, Filter, Guid, Record,
};

use super::ShipSourceSnapshot;
use super::read::Query;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_queries::ValuesOnly;
use crate::catalog_queries::ship_index::{ShipIndexSnapshot, ShipIndexValues};
use crate::catalog_queries::ship_source_values::ShipSourceValues;
use crate::catalog_queries::unlocalized_record_query::plan::Plan;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
    ParsedCatalogQueries,
};
use crate::catalog_query_session;
use crate::entity_selection::{self, Selected};
use crate::ship::{ShipIdentity, ShipSource};
use crate::ship_store_slugs::{Resolved, StoreScope, StoreSlugs};
use crate::{CatalogError, ExportAccountingError, Kind, StoreSlugSummary};

pub use crate::contract_store_slugs::ShipStoreSlug;

/// Curated Store slugs resolved for the selected canonical Ship scope.
#[derive(Debug)]
#[must_use]
pub struct ShipStoreSlugSnapshot<'mapping> {
    build: Option<Build>,
    rows: Vec<ShipStoreSlug<'mapping>>,
    summary: StoreSlugSummary,
    filter: Option<&'mapping str>,
    coverage: CatalogRecordCoverage,
}

impl<'mapping> ShipStoreSlugSnapshot<'mapping> {
    /// Borrows the Build in which Ship identities were resolved.
    #[must_use]
    pub const fn build(&self) -> Option<&Build> {
        self.build.as_ref()
    }

    /// Borrows the canonical Store slug rows in slug order.
    #[must_use]
    pub fn rows(&self) -> &[ShipStoreSlug<'mapping>] {
        &self.rows
    }

    /// Borrows curated mapping counts and unfiltered stale findings.
    #[must_use]
    pub const fn summary(&self) -> &StoreSlugSummary {
        &self.summary
    }

    /// Returns the Catalog Filter text, or none for the complete selection.
    #[must_use]
    pub const fn filter(&self) -> Option<&'mapping str> {
        self.filter
    }

    /// Borrows the read coverage of the demanded physical Ship candidates.
    #[must_use]
    pub const fn coverage(&self) -> &CatalogRecordCoverage {
        &self.coverage
    }
}

/// Supplies the curated Store slugs for the selected canonical Ship scope.
///
/// # Errors
/// Returns original-read, source-evidence, Archive-change or cancellation errors.
pub fn with_ship_store_slugs<T>(
    archive: &Archive,
    filter: Option<&Filter>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(ShipStoreSlugSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .with_ship_store_slugs(filter, cancel, inspect)
}

/// Supplies the same Store slugs from a decoded Entry bound to the Archive.
///
/// # Errors
/// Returns query errors or a source-origin mismatch for a foreign Entry.
pub fn with_ship_store_slugs_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    filter: Option<&Filter>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(ShipStoreSlugSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .with_ship_store_slugs(filter, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies Store slugs using this session's original DataForge.
    ///
    /// # Errors
    /// Returns original-read, source-evidence, Archive-change or cancellation errors.
    pub fn with_ship_store_slugs<T>(
        &self,
        filter: Option<&Filter>,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ShipStoreSlugSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_ship_store_slugs(filter, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies Store slugs using this reusable parsed DataForge view.
    ///
    /// # Errors
    /// Returns original-read, source-evidence, Archive-change or cancellation errors.
    pub fn with_ship_store_slugs<T>(
        &self,
        filter: Option<&Filter>,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ShipStoreSlugSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.with_store_mapping(&StoreSlugs::embedded()?, filter, cancel, inspect)
    }

    /// Resolves Store slugs over the complete compact Ship index in a single Ship pass.
    /// Both results share the index's coverage. Check it before relying on missing targets.
    ///
    /// # Errors
    /// Returns mapping, identity, source, Archive-change or cancellation errors.
    pub fn with_ship_index_and_store_slugs<T>(
        &self,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ShipIndexSnapshot<'_>, &[ShipStoreSlug<'_>], &StoreSlugSummary) -> T,
    ) -> Result<T, CatalogError> {
        catalog_query_session::checkpoint(cancel)?;
        self.with_index_mapping(&StoreSlugs::embedded()?, cancel, inspect)
    }

    fn with_index_mapping<T>(
        &self,
        mapping: &StoreSlugs,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ShipIndexSnapshot<'_>, &[ShipStoreSlug<'_>], &StoreSlugSummary) -> T,
    ) -> Result<T, CatalogError> {
        self.with_ship_index(CatalogRecordSelection::All, cancel, |snapshot| {
            let identities = snapshot.rows().iter().map(|row| {
                let guid = row
                    .guid()
                    .value()
                    .ok_or(ExportAccountingError::MissingFieldInspection)?;
                let class = row
                    .class_name()
                    .value()
                    .ok_or(ExportAccountingError::MissingFieldInspection)?;
                Ok::<_, CatalogError>((*guid, *class))
            });
            let resolved =
                mapping.try_resolve(identities, StoreScope::Complete, EvidenceMode::Checked)?;
            catalog_query_session::checkpoint(cancel)?;
            Ok(inspect(snapshot, &resolved.exported, &resolved.summary))
        })?
    }

    /// Supplies all Ship sources and Store slugs resolved from the same physical identities.
    /// Check the source snapshot's coverage before relying on missing Store targets.
    ///
    /// # Errors
    /// Returns mapping, identity, source, Archive-change or cancellation errors.
    pub fn with_ship_sources_and_store_slugs<T>(
        &self,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ShipSourceSnapshot<'_>, &[ShipStoreSlug<'_>], &StoreSlugSummary) -> T,
    ) -> Result<T, CatalogError> {
        catalog_query_session::checkpoint(cancel)?;
        self.with_source_mapping(&StoreSlugs::embedded()?, cancel, inspect)
    }

    fn with_source_mapping<T>(
        &self,
        mapping: &StoreSlugs,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ShipSourceSnapshot<'_>, &[ShipStoreSlug<'_>], &StoreSlugSummary) -> T,
    ) -> Result<T, CatalogError> {
        self.with_ship_sources(CatalogRecordSelection::All, cancel, |snapshot| {
            let resolved = resolve_sources(
                snapshot.rows().iter().map(ShipSource::source),
                mapping,
                StoreScope::Complete,
                EvidenceMode::Checked,
                cancel,
            )?;
            Ok(inspect(snapshot, &resolved.exported, &resolved.summary))
        })?
    }

    fn with_store_mapping<T>(
        &self,
        mapping: &StoreSlugs,
        filter: Option<&Filter>,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ShipStoreSlugSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            let plan = plan(forge, mapping, filter, cancel)?;
            let query = Query {
                archive,
                entry,
                forge,
                selection: CatalogRecordSelection::All,
                languages: &[],
                cancel,
            };
            query.run_plan(plan, |snapshot| {
                let scope = if filter.is_some() {
                    StoreScope::Filtered
                } else {
                    StoreScope::Complete
                };
                let resolved = resolve_sources(
                    snapshot.rows().iter().map(ShipSource::source),
                    mapping,
                    scope,
                    EvidenceMode::Checked,
                    cancel,
                )?;
                Ok(inspect(ShipStoreSlugSnapshot {
                    build: snapshot.build,
                    rows: resolved.exported,
                    summary: resolved.summary,
                    filter: filter.map(Filter::as_str),
                    coverage: snapshot.coverage,
                }))
            })?
        })
    }
}

impl ValuesOnly<'_, '_> {
    /// Resolves Store slugs over unassessed Ship fields including insurance.
    /// Missing targets can reflect unobserved dependencies.
    ///
    /// # Errors
    /// Returns mapping, input, Archive-change or cancellation errors.
    pub fn with_ship_sources_and_store_slugs<T>(
        &self,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ShipSourceValues<'_>, &[ShipStoreSlug<'_>], &StoreSlugSummary) -> T,
    ) -> Result<T, CatalogError> {
        catalog_query_session::checkpoint(cancel)?;
        self.with_source_mapping(&StoreSlugs::embedded()?, cancel, inspect)
    }

    fn with_source_mapping<T>(
        &self,
        mapping: &StoreSlugs,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ShipSourceValues<'_>, &[ShipStoreSlug<'_>], &StoreSlugSummary) -> T,
    ) -> Result<T, CatalogError> {
        self.with_ship_sources(CatalogRecordSelection::All, cancel, |snapshot| {
            let headers = snapshot.rows.iter().map(|ship| &ship.source);
            let resolved = resolve_sources(
                headers,
                mapping,
                StoreScope::Complete,
                EvidenceMode::ValuesOnly,
                cancel,
            )?;
            Ok(inspect(snapshot, &resolved.exported, &resolved.summary))
        })?
    }

    /// Resolves Store slugs over unassessed Ship values in one pass.
    /// Missing targets can reflect unobserved dependencies.
    ///
    /// # Errors
    /// Returns mapping, input, Archive-change or cancellation errors.
    pub fn with_ship_index_and_store_slugs<T>(
        &self,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ShipIndexValues<'_>, &[ShipStoreSlug<'_>], &StoreSlugSummary) -> T,
    ) -> Result<T, CatalogError> {
        catalog_query_session::checkpoint(cancel)?;
        self.with_index_mapping(&StoreSlugs::embedded()?, cancel, inspect)
    }

    fn with_index_mapping<T>(
        &self,
        mapping: &StoreSlugs,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ShipIndexValues<'_>, &[ShipStoreSlug<'_>], &StoreSlugSummary) -> T,
    ) -> Result<T, CatalogError> {
        self.with_ship_index(CatalogRecordSelection::All, cancel, |snapshot| {
            let identities = snapshot
                .rows
                .iter()
                .map(|row| Ok((row.guid, row.class_name)));
            let resolved =
                mapping.try_resolve(identities, StoreScope::Complete, EvidenceMode::ValuesOnly)?;
            catalog_query_session::checkpoint(cancel)?;
            Ok(inspect(snapshot, &resolved.exported, &resolved.summary))
        })?
    }
}

fn resolve_sources<'mapping, 'row, 'source: 'row>(
    headers: impl ExactSizeIterator<Item = &'row CanonicalRecordHeader<'source>>,
    mapping: &'mapping StoreSlugs,
    scope: StoreScope,
    mode: EvidenceMode,
    cancel: Option<&CancelToken>,
) -> Result<Resolved<'mapping>, CatalogError> {
    let identities = headers.map(|header| {
        let identity = ShipIdentity::read(header)?;
        Ok((identity.guid.0, identity.class_name))
    });
    let resolved = mapping.try_resolve(identities, scope, mode)?;
    catalog_query_session::checkpoint(cancel)?;
    Ok(resolved)
}

fn plan<'source>(
    forge: &'source DataForge<'source>,
    mapping: &StoreSlugs,
    filter: Option<&Filter>,
    cancel: Option<&CancelToken>,
) -> Result<Plan<'source>, CatalogError> {
    let guids = mapping.ship_guids(filter.is_some());
    Plan::read_with(
        forge,
        CatalogRecordSelection::All,
        cancel,
        None,
        |record, _, coverage| Ok(selected(record, &guids, filter, coverage)),
    )
}

fn selected(
    record: &Record<'_>,
    guids: &HashSet<Guid>,
    filter: Option<&Filter>,
    coverage: &mut CatalogRecordCoverage,
) -> bool {
    if !guids.contains(&record.guid()) {
        return false;
    }
    match entity_selection::select(record, filter) {
        Ok(Some(Selected::Entity(Kind::Ships))) => return true,
        Ok(Some(Selected::Leftover(Kind::Ships))) => coverage.skipped_leftovers += 1,
        Ok(_) => {}
        Err(_) => coverage.unreadable_headers.push(record.index()),
    }
    false
}

#[path = "store_slug_values.rs"]
mod values;

pub use values::ShipStoreSlugValues;

#[cfg(test)]
#[path = "equipment_ship_store_slug_tests.rs"]
mod tests;
