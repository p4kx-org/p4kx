// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective access to original medical item tier definitions.

use p4kx_extraction::{Archive, Build, CancelToken, DataForge, DataForgeEntry, SourceInventory};

use super::unlocalized_record_query::plan::Plan;
use super::unlocalized_record_query::record_family;
use super::values_only::Batch;
use super::{CatalogLanguageSelection, CatalogRecordCoverage, CatalogRecordSelection};
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_query_session::CatalogQuerySession;
use crate::catalog_table::DatasetAvailability;
use crate::catalog_v3::medical::medical_tier_config;
use crate::{CatalogError, Kind};

pub use crate::catalog_v3::catalog_capacity::ResourceCapacity;
pub use crate::catalog_v3::medical::med_bed_resource_consumption::MedBedResourceConsumption;
pub use crate::catalog_v3::medical::medical_tier::MedBedTier;
pub use crate::catalog_v3::medical::medical_tier_config::MedicalItemTierConfig;

/// Selected original medical tier definitions and their physical source evidence.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct MedicalItemTierSnapshot<'source> {
    /// The installed Archive Build, when known.
    pub build: Option<Build>,
    /// Availability of the original Record family.
    pub availability: DatasetAvailability,
    /// Canonical rows ordered by GUID then physical Record index.
    pub rows: Vec<MedicalItemTierConfig<'source>>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Unreadable and skipped Records within the requested scope.
    pub coverage: CatalogRecordCoverage,
}

/// Supplies original medical tier definitions by their physical Record identity.
/// Publish consumer-owned results after this function succeeds.
///
/// # Errors
/// Returns Archive, accounting, source-evidence or cancellation errors.
pub fn with_medical_item_tier_configs<T>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(MedicalItemTierSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .with_medical_item_tier_configs(selection, cancel, inspect)
}

/// Supplies original medical tier definitions from an already decoded Archive Entry.
///
/// # Errors
/// Returns query errors or a source-origin mismatch for a foreign Entry.
pub fn with_medical_item_tier_configs_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(MedicalItemTierSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .with_medical_item_tier_configs(selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies selected medical definitions through this Archive session.
    ///
    /// # Errors
    /// Returns the errors of [`with_medical_item_tier_configs`].
    pub fn with_medical_item_tier_configs<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(MedicalItemTierSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_medical_item_tier_configs(selection, cancel, inspect)
    }
}

record_family!(
    with_medical_item_tier_configs,
    MedicalItemTierSnapshot,
    MedicalItemTierConfig,
    project
);

fn project<'source>(
    forge: &'source DataForge<'source>,
    origins: &CatalogOrigins,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
) -> Result<Batch<'source, MedicalItemTierConfig<'source>>, CatalogError> {
    let plan = Plan::read(forge, Kind::MedicalItemTierConfigs, selection, cancel, None)?;
    plan.project(
        forge,
        origins,
        cancel,
        medical_tier_config::read,
        |forge, mut rows| {
            medical_tier_config::order(&mut rows);
            medical_tier_config::table(forge, rows)
        },
    )
}
