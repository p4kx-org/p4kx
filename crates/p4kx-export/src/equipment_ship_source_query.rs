// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, DataForgeEntry};

use super::ShipSource;
use super::snapshot::EquipmentSnapshot;
use crate::CatalogError;
use crate::catalog_queries::ValuesOnly;
use crate::catalog_queries::ship_index::{ShipIndexRow, ShipIndexSnapshot, ShipIndexValues};
use crate::catalog_queries::ship_source_values::ShipSourceValues;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};

#[path = "equipment_ship_source_complete.rs"]
mod complete;
#[path = "equipment_ship_source_read.rs"]
mod read;
#[path = "equipment_ships_query.rs"]
mod ships;
#[path = "equipment_ship_variants.rs"]
mod variants;
pub use ships::{ShipSnapshot, with_ships, with_ships_from};

#[derive(Clone, Copy)]
enum Scope {
    Sources,
    Canonical,
    Reduced,
}
#[path = "equipment_ship_store_slug_query.rs"]
pub(super) mod store_slugs;

pub use super::dependency_coverage::{
    EquipmentDependencyCoverage as ShipSourceDependencyCoverage,
    EquipmentEntryFailure as ShipSourceEntryFailure,
    EquipmentFailureStage as ShipSourceFailureStage,
};

/// Selected source-backed Ship fields and their resolver dependency coverage.
pub type ShipSourceSnapshot<'source> =
    EquipmentSnapshot<'source, ShipSource<'source>, ShipSourceDependencyCoverage>;

impl EquipmentSnapshot<'_, ShipIndexRow<'_>, ShipSourceDependencyCoverage> {
    /// Borrows coverage of the playability and cargo inputs.
    #[must_use]
    pub const fn dependency_coverage(&self) -> &ShipSourceDependencyCoverage {
        &self.dependency_coverage
    }
}

impl EquipmentSnapshot<'_, ShipSource<'_>, ShipSourceDependencyCoverage> {
    /// Borrows actual dependency read, projection and source-coordinate coverage.
    #[must_use]
    pub const fn dependency_coverage(&self) -> &ShipSourceDependencyCoverage {
        &self.dependency_coverage
    }
}

/// Supplies original Ship fields and sourced mass, hull and playability.
/// Publish consumer-owned changes only after outer success and coverage checks.
///
/// # Errors
/// Returns input, original-evidence, Archive-change or cancellation errors.
pub fn with_ship_sources<T>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(ShipSourceSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, languages, cancel)?
        .with_ship_sources(selection, cancel, inspect)
}

/// Supplies the same Ship source cells from a decoded Entry bound to this Archive.
///
/// # Errors
/// Returns query errors or a source-origin mismatch for a foreign Entry.
pub fn with_ship_sources_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    languages: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(ShipSourceSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(archive, entry, languages, cancel)?
        .with_ship_sources(selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies selected canonical Ship source cells through this reusable session.
    ///
    /// # Errors
    /// Returns query, original-evidence, Archive-change or cancellation errors.
    pub fn with_ship_sources<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ShipSourceSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_ship_sources(selection, cancel, inspect)
    }
}

impl ValuesOnly<'_, '_> {
    /// Supplies Ship fields, insurance and installed grids without source or completeness checks.
    /// Amounts can be partial and cannot certify a loading plan.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_ship_sources<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ShipSourceValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed
            .project_ship_query(selection, cancel, |query| query.run_source_values(inspect))
    }

    /// Supplies Ship values without assessing source contributions or cargo completeness.
    /// Amounts can be partial and cannot certify a loading plan.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_ship_index<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ShipIndexValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed
            .project_ship_query(selection, cancel, |query| query.run_index_values(inspect))
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies Ship identities, public names, attachment tags, playability and cargo totals.
    /// Check the query result, coverage and per-row cargo completeness before publication.
    ///
    /// # Errors
    /// Returns input, original-evidence, Archive-change or cancellation errors.
    pub fn with_ship_index<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ShipIndexSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.project_ship_query(selection, cancel, |query| query.run_index(inspect))
    }

    /// Supplies selected canonical Ship cells while reusing this parsed DataForge.
    ///
    /// # Errors
    /// Returns query, original-evidence, Archive-change or cancellation errors.
    pub fn with_ship_sources<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(ShipSourceSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.project_ship_query(selection, cancel, |query| query.run(inspect))
    }

    fn project_ship_query<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        project: impl FnOnce(read::Query<'_>) -> Result<T, CatalogError>,
    ) -> Result<T, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            project(read::Query {
                archive,
                entry,
                forge,
                selection,
                languages: self.languages(),
                cancel,
            })
        })
    }
}
