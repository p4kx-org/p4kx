// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Physical outcomes of Loot walks without source or dependency assessments.

use p4kx_extraction::{Build, CancelToken, EvidenceStatus, SourcedValue};
use serde::Serialize;

use super::documents;
use super::{
    LootArchetype, LootContainer, LootContainerOccurrence, LootContainerQuery, LootContainerStatus,
    LootDefinition, LootDefinitionKind, LootDocumentQuery, LootDocumentSelection,
    LootEntityContainerDocument, LootTable, SubHarvestableMultiConfig,
};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::{
    CatalogRecordSelection, DatasetAvailability, ValueSelection, ValuesOnly,
};
use crate::export_diagnostic::{ExportDiagnosticCode, ExportDiagnosticStage};
use crate::export_entry_ledger::{ArchiveEntryObservation, EntryOperation};
use crate::{
    CatalogError, CraftingWarning, StarmapTraversalBudget, export_health_entries, loot_containers,
};

#[cfg(test)]
#[path = "loot_values_tests.rs"]
mod tests;

/// A weighted or slot-preset projection with an explicit row-level evidence status.
#[derive(Debug, Serialize)]
#[must_use]
#[non_exhaustive]
pub struct LootProjection<Row> {
    /// The observed convenience row.
    #[serde(flatten)]
    pub value: Row,
    /// Field origins and dependency coverage were skipped.
    pub evidence: EvidenceStatus,
}

impl<Row> LootProjection<Row> {
    pub(super) const fn unassessed(value: Row) -> Self {
        Self {
            value,
            evidence: EvidenceStatus::Unassessed,
        }
    }
}

/// Original Loot values and weighted views without a dependency assessment.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct LootDefinitionValues<'source> {
    /// The identity of the Archive build, when known.
    pub build: Option<Build>,
    /// Availability of the source declaration independently of the selector.
    pub availability: DatasetAvailability,
    /// The selected family in canonical Catalog row order.
    pub rows: Vec<LootDefinition<'source>>,
    /// The weighted table views when the selected family is a table.
    pub tables: Vec<LootProjection<LootTable<'source>>>,
    /// The weighted archetype views when the selected family is an archetype.
    pub archetypes: Vec<LootProjection<LootArchetype<'source>>>,
    /// The slot-preset views for the selected multi-config family, in Catalog order.
    pub sub_harvestable_multi_configs: Vec<LootProjection<SubHarvestableMultiConfig<'source>>>,
    /// Unavailable harvestable dependencies reached by the multi-config projection.
    pub harvest_dependency_warning: Option<CraftingWarning>,
    /// Observed failures and excluded physical owners.
    pub selection: ValueSelection,
    /// Field origins and dependency coverage were skipped.
    pub evidence: EvidenceStatus,
}

/// An observed failure of an original descriptor, document or count operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct LootEntryFailure {
    /// Physical outer Entry, if available.
    pub entry_index: Option<usize>,
    /// Nested Entry in the container, if available.
    pub container_entry_index: Option<usize>,
    /// Operation that encountered the failure.
    pub operation: EntryOperation,
    /// Stage at which the operation failed.
    pub stage: ExportDiagnosticStage,
    /// Original diagnostic code.
    pub code: ExportDiagnosticCode,
}

/// Observations made while reading original Loot routes.
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct LootReadIssues {
    /// First unreadable Record path encountered during admission.
    pub unreadable_admission: Option<u32>,
    /// Physical Starmap owners with unreadable location markers.
    pub unreadable_markers: Vec<u32>,
    /// A placement route was interrupted, for example by a traversal limit.
    pub interrupted_placements: bool,
    /// Failed Entry operations in the observed scope.
    pub failed_entries: Vec<LootEntryFailure>,
}

impl LootReadIssues {
    pub(crate) fn retain_failures(
        &mut self,
        entries: Vec<ArchiveEntryObservation>,
    ) -> Result<(), CatalogError> {
        // Deduplication also rejects contradictory dispositions for one physical operation.
        let observed = export_health_entries::compile(entries)?;
        self.failed_entries
            .extend(observed.failed.into_iter().map(|failure| LootEntryFailure {
                entry_index: failure.source.entry_index,
                container_entry_index: failure.source.container_entry_index,
                operation: failure.source.operation,
                stage: failure.stage,
                code: failure.code,
            }));
        Ok(())
    }
}

/// A selected canonical Loot row, if observed. An empty result cannot establish absence.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct LootContainerValues {
    /// Archive Build when identified.
    pub build: Option<Build>,
    /// Selected system folder or its observed lookup state.
    pub system_anchor: SourcedValue<String>,
    /// The observed canonical row.
    pub row: Option<LootContainer>,
    /// Physical indices of the winning occurrence.
    pub occurrence: Option<LootContainerOccurrence>,
    /// Starmap Record selection failures.
    pub records: ValueSelection,
    /// Observed aliases for the requested ancestor.
    pub requested_aliases: Vec<u32>,
    /// Competing physical Starmap owners prevented selection.
    pub ambiguous_ancestor: bool,
    /// Failures encountered during the walk.
    pub issues: LootReadIssues,
    /// No source or dependency assessment was requested.
    pub evidence: EvidenceStatus,
}

/// Canonical Loot rows and observed failures in the requested traversal budget.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct LootContainerListValues {
    /// Archive Build when identified.
    pub build: Option<Build>,
    /// Observed rows in Catalog order, including unresolved parents.
    pub rows: Vec<LootContainer>,
    /// Physical Starmap header failures and skipped leftovers.
    pub selection: ValueSelection,
    /// Physical aliases inspected while resolving parent chains.
    pub ancestors: ValueSelection,
    /// Distinct containers reached by the link walk.
    pub visited_containers: usize,
    /// Number of distinct container read diagnostics.
    pub unreadable_containers: usize,
    /// Number of entity documents with competing declarations.
    pub ambiguous_documents: usize,
    /// Failures encountered during the walk.
    pub issues: LootReadIssues,
    /// No source or dependency assessment was requested.
    pub evidence: EvidenceStatus,
}

/// Reached Loot documents in physical order without an absence claim.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct LootDocumentValues {
    /// Archive Build when identified.
    pub build: Option<Build>,
    /// Requested physical scope.
    pub selection: LootDocumentSelection,
    /// Physical Record that admitted the walk, when observed.
    pub admission_record: Option<SourcedValue<u32>>,
    /// Observed rows ordered by outer and nested Entry indices.
    pub rows: Vec<LootEntityContainerDocument>,
    /// Number of distinct Loot outer Entries visited.
    pub visited_loot_containers: usize,
    /// Whether a specifically requested container was reached.
    pub reached_container: bool,
    /// Failures encountered during the walk.
    pub issues: LootReadIssues,
    /// No source or dependency assessment was requested.
    pub evidence: EvidenceStatus,
}

impl ValuesOnly<'_, '_> {
    /// Supplies ordered Loot definitions and their weighted and slot-preset values.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn with_loot_definitions<T>(
        &self,
        family: LootDefinitionKind,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(LootDefinitionValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            super::read::Query {
                archive,
                entry,
                forge,
                family,
                selection,
                cancel,
            }
            .values()
            .map(inspect)
        })
    }

    /// Selects one observed Loot row without certifying absence.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn read_loot_container(
        &self,
        query: LootContainerQuery<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<LootContainerValues, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let origins = entry.record_values(archive)?;
            let input = OriginalCatalogInput::new(forge, &origins);
            let (system_anchor, mut selected) =
                loot_containers::select_physical(archive, forge, &input, query, cancel)?;
            selected.issues.unreadable_markers =
                std::mem::take(&mut selected.records.incomplete_fields);
            Ok(LootContainerValues {
                build: archive.build().cloned(),
                system_anchor,
                row: selected.row,
                occurrence: selected.occurrence,
                records: ValueSelection::physical(selected.records),
                requested_aliases: selected.requested_aliases,
                ambiguous_ancestor: selected.status == LootContainerStatus::Ambiguous,
                issues: selected.issues,
                evidence: EvidenceStatus::Unassessed,
            })
        })
    }

    /// Reads observed Loot containers up to the requested traversal budget.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn read_loot_containers(
        &self,
        budget: StarmapTraversalBudget,
        cancel: Option<&CancelToken>,
    ) -> Result<LootContainerListValues, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let origins = entry.record_values(archive)?;
            let input = OriginalCatalogInput::new(forge, &origins);
            let result = loot_containers::read_all(archive, forge, &input, budget, cancel)?;
            let mut coverage = result.coverage;
            let mut issues = result.issues;
            issues.unreadable_markers = std::mem::take(&mut coverage.ancestors.incomplete_fields);
            Ok(LootContainerListValues {
                build: archive.build().cloned(),
                rows: result.rows,
                selection: ValueSelection::physical(coverage.selection),
                ancestors: ValueSelection::physical(coverage.ancestors),
                visited_containers: coverage.visited_containers,
                unreadable_containers: coverage.unreadable_containers,
                ambiguous_documents: coverage.ambiguous_documents,
                issues,
                evidence: EvidenceStatus::Unassessed,
            })
        })
    }

    /// Reads reached entity documents without certifying completeness or exclusion.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn read_loot_documents(
        &self,
        query: LootDocumentQuery<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<LootDocumentValues, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            documents::read::values(archive, entry, forge, query, cancel)
        })
    }
}
