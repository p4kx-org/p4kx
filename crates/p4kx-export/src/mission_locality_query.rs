// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective access to original mission locality definitions.

use p4kx_extraction::{Archive, Build, CancelToken, DataForge, DataForgeEntry, SourceInventory};

use super::unlocalized_record_query::plan::Plan;
use super::unlocalized_record_query::record_family;
use super::values_only::Batch;
use super::{CatalogLanguageSelection, CatalogRecordCoverage, CatalogRecordSelection};
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_query_session::CatalogQuerySession;
use crate::catalog_table::DatasetAvailability;
use crate::catalog_v3::mission_locality_definition;
use crate::{CatalogError, Kind};

pub use mission_locality_definition::MissionLocalityDefinition;

/// Selected original mission locality definitions and their physical source evidence.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct MissionLocalitySnapshot<'source> {
    /// The installed Archive Build, when known.
    pub build: Option<Build>,
    /// Availability of the original Record family.
    pub availability: DatasetAvailability,
    /// Canonical rows ordered by GUID then physical Record index.
    pub rows: Vec<MissionLocalityDefinition<'source>>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Unreadable, incomplete and skipped Records within the requested scope.
    pub coverage: CatalogRecordCoverage,
}

/// Supplies original mission locality definitions by their physical Record identity.
/// Publish consumer-owned results after this function succeeds.
///
/// # Errors
/// Returns Archive, accounting, source-evidence or cancellation errors.
pub fn with_mission_localities<T>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(MissionLocalitySnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .with_mission_localities(selection, cancel, inspect)
}

/// Supplies original mission locality definitions from an already decoded Archive Entry.
///
/// # Errors
/// Returns query errors or a source-origin mismatch for a foreign Entry.
pub fn with_mission_localities_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(MissionLocalitySnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .with_mission_localities(selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies selected mission localities through this Archive session.
    ///
    /// # Errors
    /// Returns the errors of [`with_mission_localities`].
    pub fn with_mission_localities<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(MissionLocalitySnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_mission_localities(selection, cancel, inspect)
    }
}

record_family!(
    with_mission_localities,
    MissionLocalitySnapshot,
    MissionLocalityDefinition,
    project
);

fn project<'source>(
    forge: &'source DataForge<'source>,
    origins: &CatalogOrigins,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
) -> Result<Batch<'source, MissionLocalityDefinition<'source>>, CatalogError> {
    let plan = Plan::read(forge, Kind::MissionLocalities, selection, cancel, None)?;
    plan.project(
        forge,
        origins,
        cancel,
        mission_locality_definition::read,
        mission_locality_definition::table,
    )
}
