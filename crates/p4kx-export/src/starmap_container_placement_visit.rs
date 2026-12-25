// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, ArchiveWatch, CancelToken, EvidenceMode, ProvenanceMode, SourceInventory,
};

use super::coverage::{compile_entry_counts, descriptor_inventory_complete, entry_counts_complete};
use super::system_roots::{self, RootChoice};
use super::{
    ContainerInstance, ContainerSystemRoot, ContainerSystemRootInventory, DatasetAvailability,
    ExportEntryCounts, UnresolvedContainerLink,
};
use crate::catalog_query_session::checkpoint;
use crate::catalog_read::original::with_entry_capture_mode;
use crate::export_ledger::ExportLedger;
use crate::starmap_containers::finish_route_coverage;
use crate::starmap_index::{Index, SystemRootCandidates};
use crate::starmap_parse::DescriptorScope;
use crate::starmap_walk::{ContainerPlacementSink, PlacementRows, SystemRead};
use crate::{CatalogError, ExportAccountingError, StarmapTraversalBudget};

/// One row or original root completion event from the full container placement visit.
#[derive(Debug)]
#[non_exhaustive]
pub enum ContainerPlacementEvent<'visit> {
    /// The next resolved occurrence in the Normal writer's traversal.
    Instance(&'visit ContainerInstance),
    /// The next authored unresolved link in the Normal writer's traversal.
    UnresolvedLink(&'visit UnresolvedContainerLink),
    /// The completed attempts for the preceding root's rows.
    RootCompleted(&'visit ContainerPlacementRootVisit),
}

/// Observed row counts for the two placement tables.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub struct ContainerPlacementRowCounts {
    /// Resolved container occurrences.
    pub instances: usize,
    /// Authored unresolved links.
    pub unresolved_links: usize,
}

impl ContainerPlacementRowCounts {
    pub(crate) fn record_instance(&mut self) -> Result<(), CatalogError> {
        self.instances = add_count(self.instances, 1)?;
        Ok(())
    }

    pub(crate) fn record_unresolved_link(&mut self) -> Result<(), CatalogError> {
        self.unresolved_links = add_count(self.unresolved_links, 1)?;
        Ok(())
    }

    pub(super) fn add(self, other: Self) -> Result<Self, CatalogError> {
        Ok(Self {
            instances: add_count(self.instances, other.instances)?,
            unresolved_links: add_count(self.unresolved_links, other.unresolved_links)?,
        })
    }
}

/// The full attempt to read one uniquely selected system root.
#[derive(Debug)]
#[non_exhaustive]
pub struct ContainerPlacementRootVisit {
    /// Original physical system root Entry index.
    pub root_entry_index: u32,
    /// Rows emitted for this root.
    pub rows: ContainerPlacementRowCounts,
    /// Observed root-relative descriptor and traversal coverage.
    pub coverage: ContainerPlacementRootCoverage,
    /// Empty source registers for a marker-only result.
    pub source_inventory: SourceInventory,
}

/// Original coverage of both placement tables for one physical system.
#[derive(Debug)]
#[non_exhaustive]
pub struct ContainerPlacementRootCoverage {
    /// Whether the directory and descriptor survey establish the source scope.
    pub descriptor_inventory_complete: bool,
    /// Whether admitted descendant routes could be fully traversed.
    pub routes_complete: bool,
    /// Distinct physical descriptors whose reads were attempted within this root.
    pub attempted_descriptors: usize,
    /// Occurrences whose container body could not be read or parsed.
    pub unreadable_containers: usize,
    /// Occurrences with conclusive original lookup evidence for a missing target.
    pub verified_missing_containers: usize,
    /// Occurrences whose missing target could not be verified.
    pub unverified_missing_containers: usize,
    /// Malformed or stopped Child placement operations.
    pub malformed_children: usize,
    /// Physical and authored Entry outcomes within the selected scope.
    pub source_entries: ExportEntryCounts,
}

impl ContainerPlacementRootCoverage {
    /// Whether the root supplies conclusive coverage of both placement tables.
    #[must_use]
    pub const fn is_complete(&self) -> bool {
        self.descriptor_inventory_complete
            && self.routes_complete
            && self.unreadable_containers == 0
            && self.unverified_missing_containers == 0
            && self.malformed_children == 0
            && entry_counts_complete(&self.source_entries)
    }

    pub(super) fn measure(
        directory_complete: bool,
        attempted_descriptors: usize,
        read: &SystemRead,
        mut ledger: ExportLedger,
    ) -> Result<Self, CatalogError> {
        let routes_complete = finish_route_coverage(std::slice::from_ref(read), &mut ledger);
        let descriptor_inventory_complete =
            directory_complete && descriptor_inventory_complete(&ledger);
        let unverified_missing_containers = read
            .missing
            .checked_sub(read.verified_missing)
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let source_entries = compile_entry_counts(ledger)?;
        Ok(Self {
            descriptor_inventory_complete,
            routes_complete,
            attempted_descriptors,
            unreadable_containers: read.unreadable,
            verified_missing_containers: read.verified_missing,
            unverified_missing_containers,
            malformed_children: read.malformed,
            source_entries,
        })
    }
}

/// Scope and counts established by a full container placement visit.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct ContainerPlacementVisitSummary {
    /// Original physical system-root directory choices.
    pub root_inventory: ContainerSystemRootInventory,
    /// Shared source-family availability for the two placement tables.
    pub availability: DatasetAvailability,
    /// Number of physical system roots that reported a completed attempt.
    pub visited_roots: usize,
    /// Rows emitted across all visited roots.
    pub rows: ContainerPlacementRowCounts,
    complete: bool,
}

impl ContainerPlacementVisitSummary {
    /// Whether root selection and traversal supply complete evidence for both tables.
    #[must_use]
    pub const fn is_complete(&self) -> bool {
        self.complete
    }
}

/// Visits the unfiltered container placement tables in Normal traversal order.
/// Commit consumer-owned output after successful completion with the required coverage.
///
/// # Errors
/// Returns input, evidence, Archive mutation, visitor or cancellation errors.
pub fn visit_container_placements(
    archive: &Archive,
    cancel: Option<&CancelToken>,
    mut visit: impl FnMut(ContainerPlacementEvent<'_>) -> Result<(), CatalogError>,
) -> Result<ContainerPlacementVisitSummary, CatalogError> {
    let mut output = Containers {
        visit: &mut visit,
        complete: true,
        visited_roots: 0,
        rows: ContainerPlacementRowCounts::default(),
    };
    let root_inventory = visit_roots(archive, cancel, &mut output)?;
    Ok(ContainerPlacementVisitSummary {
        availability: availability(&root_inventory),
        complete: root_inventory.is_complete() && output.complete,
        root_inventory,
        visited_roots: output.visited_roots,
        rows: output.rows,
    })
}

impl ContainerPlacementSink for Containers<'_> {
    fn instance(&mut self, row: &ContainerInstance) -> Result<(), CatalogError> {
        (self.visit)(ContainerPlacementEvent::Instance(row))
    }

    fn unresolved(&mut self, row: &UnresolvedContainerLink) -> Result<(), CatalogError> {
        (self.visit)(ContainerPlacementEvent::UnresolvedLink(row))
    }
}

struct Containers<'visit> {
    visit: &'visit mut dyn FnMut(ContainerPlacementEvent<'_>) -> Result<(), CatalogError>,
    complete: bool,
    visited_roots: usize,
    rows: ContainerPlacementRowCounts,
}

impl RootOutput for Containers<'_> {
    const SCOPE: DescriptorScope = DescriptorScope::ContainerRows(EvidenceMode::Checked);

    fn rows(&mut self) -> PlacementRows<'_> {
        PlacementRows::ContainerVisitor(self)
    }

    fn complete(&mut self, root: RootRead) -> Result<(), CatalogError> {
        self.rows = self.rows.add(root.read.visited_container_rows)?;
        self.visited_roots = add_count(self.visited_roots, 1)?;
        self.complete &= root.coverage.is_complete();
        (self.visit)(ContainerPlacementEvent::RootCompleted(
            &ContainerPlacementRootVisit {
                root_entry_index: root.root_entry_index,
                rows: root.read.visited_container_rows,
                coverage: root.coverage,
                source_inventory: root.source_inventory,
            },
        ))
    }
}

pub(super) struct RootRead {
    pub(super) root_entry_index: u32,
    pub(super) read: SystemRead,
    pub(super) coverage: ContainerPlacementRootCoverage,
    pub(super) source_inventory: SourceInventory,
}

pub(super) trait RootOutput {
    const SCOPE: DescriptorScope;
    fn rows(&mut self) -> PlacementRows<'_>;
    fn complete(&mut self, root: RootRead) -> Result<(), CatalogError>;
}

pub(super) fn visit_roots(
    archive: &Archive,
    cancel: Option<&CancelToken>,
    output: &mut impl RootOutput,
) -> Result<ContainerSystemRootInventory, CatalogError> {
    checkpoint(cancel)?;
    let watch = ArchiveWatch::new(archive);
    let index = Index::new(archive);
    let choices = system_roots::choose_roots(&index, cancel)?;
    let inventory = system_roots::capture_roots(archive, &index, &choices, cancel)?;
    for_each_root(
        &choices,
        &inventory.roots,
        cancel,
        |choice, position, entry| {
            let completed = visit_root(
                archive,
                &index,
                (choice, position, entry),
                inventory.directory_complete(),
                cancel,
                output,
            )?;
            watch.check()?;
            output.complete(completed)
        },
    )?;
    watch.check()?;
    Ok(inventory)
}

pub(super) fn for_each_root(
    choices: &[RootChoice<'_>],
    roots: &[ContainerSystemRoot],
    cancel: Option<&CancelToken>,
    mut visit: impl FnMut(&RootChoice<'_>, usize, u32) -> Result<(), CatalogError>,
) -> Result<(), CatalogError> {
    for (choice, root) in choices.iter().zip(roots) {
        checkpoint(cancel)?;
        let SystemRootCandidates::Unique(position) = &choice.candidates else {
            continue;
        };
        let entry = root
            .selected_entry()
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        visit(choice, **position, entry.entry_index())?;
    }
    checkpoint(cancel)
}

fn visit_root<Output: RootOutput>(
    archive: &Archive,
    index: &Index<'_>,
    (choice, position, root_entry_index): (&RootChoice<'_>, usize, u32),
    directory_complete: bool,
    cancel: Option<&CancelToken>,
    output: &mut Output,
) -> Result<RootRead, CatalogError> {
    with_entry_capture_mode(archive, ProvenanceMode::MarkersOnly, |capture| {
        let super::RootRead {
            attempted_descriptors,
            system: read,
            observations: ledger,
            ..
        } = super::read_root(
            archive,
            index,
            capture,
            cancel,
            StarmapTraversalBudget::new(),
            (&choice.system, position),
            (Output::SCOPE, output.rows()),
        )?;
        checkpoint(cancel)?;
        let coverage = ContainerPlacementRootCoverage::measure(
            directory_complete,
            attempted_descriptors,
            &read,
            ledger,
        )?;
        let source_inventory = capture.source_uses().finish_with(|| checkpoint(cancel))?;
        Ok(RootRead {
            root_entry_index,
            read,
            coverage,
            source_inventory,
        })
    })
}

pub(super) fn availability(inventory: &ContainerSystemRootInventory) -> DatasetAvailability {
    DatasetAvailability::from_observation(
        inventory.directory_complete(),
        !inventory.roots.is_empty(),
    )
}

pub(super) fn add_count(left: usize, right: usize) -> Result<usize, CatalogError> {
    Ok(left
        .checked_add(right)
        .ok_or(ExportAccountingError::CounterOverflow)?)
}
