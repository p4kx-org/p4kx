// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde::Serialize;

use super::ContainerPlacementRootCoverage;
use crate::export_entry_counts::ExportEntryCounts;
use crate::export_health_entries;
use crate::export_ledger::ExportLedger;
use crate::starmap_walk::SystemRead;
use crate::{CatalogError, Kind};

/// Outcome of selecting the requested physical Entry as the canonical system root.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum ContainerRootStatus {
    /// The requested root is the unique canonical Entry.
    Selected,
    /// A complete Archive directory supplies no canonical root at the requested index.
    Absent,
    /// More than one physical Entry matches the canonical root path.
    Ambiguous,
    /// The directory cannot establish that the requested root is missing.
    Unavailable,
}

/// Quality of the route evidence for one root, independent of the number of matching rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum ContainerTraversalStatus {
    /// Every route was examined or the root is conclusively absent.
    Complete,
    /// Only targets proven absent from the Archive prevented full traversal.
    VerifiedAbsences,
    /// At least one outcome remains uncertain.
    Incomplete,
}

/// Observed coverage of one system's container descriptor reads and placement traversal.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ContainerPlacementCoverage {
    /// Outcome of selecting the requested root.
    pub root: ContainerRootStatus,
    /// Whether original descriptor enumeration could establish its full selected inventory.
    pub source_inventory_complete: bool,
    /// Whether every admitted descendant route was traversable within the requested budget.
    pub routes_complete: bool,
    /// True when the caller's Child occurrence budget stopped a route.
    pub placement_budget_exhausted: bool,
    /// Distinct physical descriptor body reads attempted from the selected root.
    pub attempted_descriptors: usize,
    /// Occurrences whose container body was unavailable or unparseable.
    pub unreadable_containers: usize,
    /// Occurrences whose declared target was missing.
    pub missing_containers: usize,
    /// Missing occurrences whose target absence is proven by the Archive directory.
    pub verified_missing_containers: usize,
    /// Coverage of the whole root, including routes outside the selected occurrence.
    pub traversal: ContainerTraversalStatus,
    /// Malformed or stopped Child placement operations.
    pub malformed_children: usize,
    /// Physical and authored Entry outcomes counted by the canonical Entry health compiler.
    pub source_entries: ExportEntryCounts,
}

impl ContainerPlacementCoverage {
    /// Whether the query can assert the absence of further matching occurrences.
    #[must_use]
    pub const fn is_complete(&self) -> bool {
        matches!(
            self.root,
            ContainerRootStatus::Selected | ContainerRootStatus::Absent
        ) && self.source_inventory_complete
            && self.routes_complete
            && self.unreadable_containers == 0
            && self.missing_containers == 0
            && self.malformed_children == 0
            && entry_counts_complete(&self.source_entries)
    }
}

impl ContainerPlacementCoverage {
    pub(super) fn measure(
        root: ContainerRootStatus,
        directory_complete: bool,
        attempted_descriptors: usize,
        read: &SystemRead,
        ledger: ExportLedger,
    ) -> Result<Self, CatalogError> {
        let observed = ContainerPlacementRootCoverage::measure(
            directory_complete,
            attempted_descriptors,
            read,
            ledger,
        )?;
        let root_resolved = matches!(
            root,
            ContainerRootStatus::Selected | ContainerRootStatus::Absent
        );
        let traversal =
            if !root_resolved || read.placement_budget_exhausted || !observed.is_complete() {
                ContainerTraversalStatus::Incomplete
            } else if observed.verified_missing_containers > 0 {
                ContainerTraversalStatus::VerifiedAbsences
            } else {
                ContainerTraversalStatus::Complete
            };
        let routes_complete = root_resolved
            && observed.routes_complete
            && read.unreadable == 0
            && read.missing == 0
            && read.malformed == 0;
        Ok(Self {
            root,
            source_inventory_complete: root_resolved && observed.descriptor_inventory_complete,
            routes_complete,
            placement_budget_exhausted: read.placement_budget_exhausted,
            attempted_descriptors,
            unreadable_containers: read.unreadable,
            missing_containers: read.missing,
            verified_missing_containers: observed.verified_missing_containers,
            traversal,
            malformed_children: read.malformed,
            source_entries: observed.source_entries,
        })
    }
}

pub(super) fn descriptor_inventory_complete(ledger: &ExportLedger) -> bool {
    !ledger
        .incomplete_inventories
        .contains(&Kind::StarmapObjects)
}

pub(super) fn compile_entry_counts(
    ledger: ExportLedger,
) -> Result<ExportEntryCounts, CatalogError> {
    let entries = export_health_entries::compile(ledger.entries)?;
    Ok(export_health_entries::counts(
        Kind::StarmapObjects,
        &entries.sources,
    )?)
}

pub(super) const fn entry_counts_complete(counts: &ExportEntryCounts) -> bool {
    counts.failed_required_reads == 0
        && counts.failed_projections == 0
        && counts.failed_dependencies == 0
        && counts.failed_selection_candidates == 0
}
