// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, Build, CancelToken, SourceInventory};

use super::{LootContainer, LootDocumentAdmission, entries_complete};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, ParsedCatalogQueries,
};
use crate::catalog_query_session::checkpoint;
use crate::export_entry_counts::ExportEntryCounts;
use crate::{CatalogError, StarmapTraversalBudget, loot_containers};

/// Admission and original read coverage for the unfiltered Loot container list.
#[derive(Debug)]
#[non_exhaustive]
pub struct LootContainerCoverage {
    /// Whether a physical Record activates the Catalog's placement walk.
    pub admission: LootDocumentAdmission,
    /// Whether all system seeds were established within the traversal budget.
    pub placements_complete: bool,
    /// Whether all reachable entity links were examined.
    pub links_complete: bool,
    /// Physical Starmap header selection across the DataForge.
    pub selection: CatalogRecordCoverage,
    /// Physical aliases inspected while resolving parent chains.
    pub ancestors: CatalogRecordCoverage,
    /// Operations on placement descriptors.
    pub placement_entries: ExportEntryCounts,
    /// Operations on reached entity documents and count inputs.
    pub loot_entries: ExportEntryCounts,
    /// Number of distinct outer containers reached by the link walk.
    pub visited_containers: usize,
    /// Number of distinct container read diagnostics.
    pub unreadable_containers: usize,
    /// Number of entity documents with competing declarations.
    pub ambiguous_documents: usize,
}

impl LootContainerCoverage {
    /// Returns whether the complete canonical key search succeeded. Inspect individual field states separately.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        match self.admission {
            LootDocumentAdmission::Absent => true,
            LootDocumentAdmission::Unavailable => false,
            LootDocumentAdmission::Selected => {
                self.placements_complete
                    && self.links_complete
                    && entries_complete(self.placement_entries)
                    && entries_complete(self.loot_entries)
                    && self.unreadable_containers == 0
                    && [&self.selection, &self.ancestors]
                        .into_iter()
                        .all(|coverage| {
                            coverage.unreadable_headers.is_empty()
                                && coverage.unreadable_bodies.is_empty()
                                && coverage.incomplete_fields.is_empty()
                        })
            }
        }
    }
}

/// All observed canonical Loot containers in Catalog order, including unresolved parents.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct LootContainerListSnapshot {
    /// Original Archive Build, when known.
    pub build: Option<Build>,
    /// Canonical rows, which can be partial when coverage is incomplete.
    pub rows: Vec<LootContainer>,
    /// Original admission, placement, link and parent read outcomes.
    pub coverage: LootContainerCoverage,
    /// Empty source inventory for this marker-only query.
    pub source_inventory: SourceInventory,
}

/// Reads the unfiltered canonical Loot container array in one placement and link walk.
///
/// # Errors
/// Returns original input, evidence, Archive change or cancellation errors.
pub fn read_loot_containers(
    archive: &Archive,
    budget: StarmapTraversalBudget,
    cancel: Option<&CancelToken>,
) -> Result<LootContainerListSnapshot, CatalogError> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .read_loot_containers(budget, cancel)
}

impl CatalogQuerySession<'_> {
    /// Reads the unfiltered Loot container array through this Archive session.
    ///
    /// # Errors
    /// Returns original input, evidence, Archive change or cancellation errors.
    pub fn read_loot_containers(
        &self,
        budget: StarmapTraversalBudget,
        cancel: Option<&CancelToken>,
    ) -> Result<LootContainerListSnapshot, CatalogError> {
        self.parsed(cancel)?.read_loot_containers(budget, cancel)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Reads the unfiltered Loot container array using the parsed DataForge.
    ///
    /// # Errors
    /// Returns original input, evidence, Archive change or cancellation errors.
    pub fn read_loot_containers(
        &self,
        budget: StarmapTraversalBudget,
        cancel: Option<&CancelToken>,
    ) -> Result<LootContainerListSnapshot, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            let origins = entry.records(archive)?;
            let input = OriginalCatalogInput::new(forge, &origins);
            let result = loot_containers::read_all(archive, forge, &input, budget, cancel)?;
            checkpoint(cancel)?;
            let source_inventory = origins.uses.finish_with(|| checkpoint(cancel))?;
            Ok(LootContainerListSnapshot {
                build: archive.build().cloned(),
                rows: result.rows,
                coverage: result.coverage,
                source_inventory,
            })
        })
    }
}
