// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective access to original cargo manifest definitions.

use p4kx_extraction::{Archive, Build, CancelToken, DataForge, DataForgeEntry, SourceInventory};

use super::unlocalized_record_query::plan::Plan;
use super::unlocalized_record_query::record_family;
use super::values_only::Batch;
use super::{CatalogLanguageSelection, CatalogRecordCoverage, CatalogRecordSelection};
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_query_session::CatalogQuerySession;
use crate::catalog_table::DatasetAvailability;
use crate::catalog_v3::cargo_manifest;
use crate::{CatalogError, Kind};

pub use cargo_manifest::{
    CargoFillCapacity, CargoManifestDefinition, CargoQuantityAlgorithm, CargoResource,
    CargoResourceSlot, CargoSpawnRule,
};

/// Selected original cargo manifest definitions and their physical source evidence.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct CargoManifestSnapshot<'source> {
    /// The installed Archive Build, when known.
    pub build: Option<Build>,
    /// Availability of the original Record family.
    pub availability: DatasetAvailability,
    /// Canonical rows ordered by GUID then physical Record index.
    pub rows: Vec<CargoManifestDefinition<'source>>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Unreadable, incomplete and skipped Records within the requested scope.
    pub coverage: CatalogRecordCoverage,
}

/// Supplies original cargo manifest definitions by their physical Record identity.
/// Publish consumer-owned results after this function succeeds.
///
/// # Errors
/// Returns Archive, accounting, source-evidence or cancellation errors.
pub fn with_cargo_manifests<T>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(CargoManifestSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .with_cargo_manifests(selection, cancel, inspect)
}

/// Supplies original cargo manifest definitions from an already decoded Archive Entry.
///
/// # Errors
/// Returns query errors or a source-origin mismatch for a foreign Entry.
pub fn with_cargo_manifests_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(CargoManifestSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .with_cargo_manifests(selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies selected cargo manifests through this Archive session.
    ///
    /// # Errors
    /// Returns the errors of [`with_cargo_manifests`].
    pub fn with_cargo_manifests<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(CargoManifestSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_cargo_manifests(selection, cancel, inspect)
    }
}

record_family!(
    with_cargo_manifests,
    CargoManifestSnapshot,
    CargoManifestDefinition,
    project
);

fn project<'source>(
    forge: &'source DataForge<'source>,
    origins: &CatalogOrigins,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
) -> Result<Batch<'source, CargoManifestDefinition<'source>>, CatalogError> {
    let plan = Plan::read(forge, Kind::CargoManifests, selection, cancel, None)?;
    plan.project(
        forge,
        origins,
        cancel,
        cargo_manifest::read,
        cargo_manifest::table,
    )
}
