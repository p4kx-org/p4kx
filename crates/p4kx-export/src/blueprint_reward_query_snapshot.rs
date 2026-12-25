// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Build, EvidenceStatus, SourceInventory};

use super::BlueprintRewardSource;
use crate::catalog_queries::{
    CatalogRecordCoverage, CatalogRecordSelection, DatasetAvailability, ValueSelection,
};

/// Selects original owners or physical targets of the canonical reward-source survey.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum BlueprintRewardSelection {
    /// Reads selected source owners and their demanded pool dependencies.
    SourceOwners(CatalogRecordSelection),
    /// Surveys all source Records for links to the selected physical pool targets.
    TargetPools(CatalogRecordSelection),
}

/// Original reward occurrences with separate source-survey and pool-dependency coverage.
#[derive(Debug)]
#[must_use]
pub struct BlueprintRewardSnapshot<'source> {
    pub(super) build: Option<Build>,
    pub(super) availability: DatasetAvailability,
    pub(super) selection: BlueprintRewardSelection,
    pub(super) rows: Vec<BlueprintRewardSource<'source>>,
    pub(super) source_inventory: SourceInventory,
    pub(super) source_coverage: CatalogRecordCoverage,
    pub(super) pool_coverage: CatalogRecordCoverage,
    pub(super) source_records_read: usize,
    pub(super) pool_records_read: usize,
}

impl<'source> BlueprintRewardSnapshot<'source> {
    /// Borrows the installed Build when one was identified.
    #[must_use]
    pub const fn build(&self) -> Option<&Build> {
        self.build.as_ref()
    }

    /// Returns the original pool-family availability, independently of selected row count.
    #[must_use]
    pub const fn availability(&self) -> DatasetAvailability {
        self.availability
    }

    /// Returns the selection and whether its source survey is scoped or global.
    #[must_use]
    pub const fn selection(&self) -> BlueprintRewardSelection {
        self.selection
    }

    /// Borrows rows in physical source Record order and original occurrence order.
    #[must_use]
    pub fn rows(&self) -> &[BlueprintRewardSource<'source>] {
        &self.rows
    }

    /// Borrows the empty source inventory of this marker-only result.
    #[must_use]
    pub const fn source_inventory(&self) -> &SourceInventory {
        &self.source_inventory
    }

    /// Borrows gaps in the actual selected-owner or global source survey.
    /// An empty target selection has zero source reads and performs no source survey.
    #[must_use]
    pub const fn source_coverage(&self) -> &CatalogRecordCoverage {
        &self.source_coverage
    }

    /// Borrows gaps in classification and reading of demanded physical pool dependencies.
    #[must_use]
    pub const fn pool_coverage(&self) -> &CatalogRecordCoverage {
        &self.pool_coverage
    }

    /// Returns the number of actual source-body attempts, including zero-match and failed reads.
    #[must_use]
    pub const fn source_records_read(&self) -> usize {
        self.source_records_read
    }

    /// Returns the number of distinct physical pool-body attempts.
    #[must_use]
    pub const fn pool_records_read(&self) -> usize {
        self.pool_records_read
    }
}

/// Physical reward occurrences without field origins or dependency assessment.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct BlueprintRewardValues<'source> {
    /// Build of the Archive.
    pub build: Option<Build>,
    /// Presence of the pool Record family in the schema.
    pub availability: DatasetAvailability,
    /// Requested owner or inverse target scope.
    pub selection: BlueprintRewardSelection,
    /// Rewards in physical source and occurrence order.
    pub rows: Vec<BlueprintRewardSource<'source>>,
    /// Failures encountered while reading source owners.
    pub source_selection: ValueSelection,
    /// Physical selection failures among the required target pools.
    pub pool_selection: ValueSelection,
    /// Number of source body attempts, including failed reads and unmatched owners.
    pub source_records_read: usize,
    /// Number of distinct pool body attempts.
    pub pool_records_read: usize,
    /// Field and dependency assessment status.
    pub evidence: EvidenceStatus,
}
