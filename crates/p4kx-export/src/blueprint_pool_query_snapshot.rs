// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Build, EvidenceStatus, SourceInventory};

use super::{BlueprintPoolDefinition, BlueprintPoolWeights};
use crate::catalog_queries::{
    CatalogRecordCoverage, DatasetAvailability, ValueSelection, values_only,
};
use crate::catalog_text_contract::{CanonicalText, GameTextRef};

/// Original physical Blueprint-pool rows with their own source and coverage context.
#[derive(Debug)]
#[must_use]
pub struct BlueprintPoolSnapshot<'source> {
    pub(super) build: Option<Build>,
    pub(super) availability: DatasetAvailability,
    pub(super) rows: Vec<BlueprintPoolDefinition<'source>>,
    pub(super) weights: Vec<BlueprintPoolWeights>,
    pub(super) game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    pub(super) source_inventory: SourceInventory,
    pub(super) coverage: CatalogRecordCoverage,
}

impl<'source> BlueprintPoolSnapshot<'source> {
    /// Borrows the installed Build when one was identified.
    #[must_use]
    pub const fn build(&self) -> Option<&Build> {
        self.build.as_ref()
    }

    /// Returns availability of the declared original pool family.
    #[must_use]
    pub const fn availability(&self) -> DatasetAvailability {
        self.availability
    }

    /// Borrows canonical GUID-ordered rows with physical-index ties.
    #[must_use]
    pub fn rows(&self) -> &[BlueprintPoolDefinition<'source>] {
        &self.rows
    }

    /// Borrows weight projections in the same physical definition order.
    #[must_use]
    pub fn weights(&self) -> &[BlueprintPoolWeights] {
        &self.weights
    }

    /// Borrows protected name keys and any explicitly requested translations.
    #[must_use]
    pub fn game_texts(&self) -> &[CanonicalText<'source, GameTextRef>] {
        &self.game_texts
    }

    /// Resolves a protected reference to its original key in this query.
    #[must_use]
    pub fn game_text(
        &self,
        reference: &GameTextRef,
    ) -> Option<&CanonicalText<'source, GameTextRef>> {
        values_only::game_text(&self.game_texts, reference)
    }

    /// Borrows the empty source inventory of this marker-only result.
    #[must_use]
    pub const fn source_inventory(&self) -> &SourceInventory {
        &self.source_inventory
    }

    /// Borrows selected original header, body and field coverage.
    #[must_use]
    pub const fn coverage(&self) -> &CatalogRecordCoverage {
        &self.coverage
    }
}

/// Blueprint pools and their weights without field origins or dependency assessment.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct BlueprintPoolValues<'source> {
    /// Build of the Archive.
    pub build: Option<Build>,
    /// Presence of the pool Record family in the schema.
    pub availability: DatasetAvailability,
    /// Pool definitions ordered by GUID and physical Record index.
    pub rows: Vec<BlueprintPoolDefinition<'source>>,
    /// Total weights in the same order as the definitions.
    pub weights: Vec<BlueprintPoolWeights>,
    /// Protected names with any explicitly requested translations.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Unreadable records and excluded leftovers.
    pub selection: ValueSelection,
    /// Field and dependency assessment status.
    pub evidence: EvidenceStatus,
}

impl<'source> BlueprintPoolValues<'source> {
    /// Resolves a protected name among the selected pools' translations.
    #[must_use]
    pub fn game_text(
        &self,
        reference: &GameTextRef,
    ) -> Option<&CanonicalText<'source, GameTextRef>> {
        values_only::game_text(&self.game_texts, reference)
    }
}
