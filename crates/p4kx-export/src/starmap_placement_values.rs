// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::{Archive, ArchiveWatch, Build, CancelToken, EvidenceStatus};

use super::system_roots::{self, RootChoice};
use super::{
    ContainerInstance, ContainerPlacementSelection, ContainerRootStatus, ContainerSystemRoot,
    LocationInstance, LocationPhysicsDescriptorSelection, LocationPhysicsDescriptorValues,
    LocationPhysicsGrid, RootRead, UnresolvedContainerLink,
};
use crate::catalog_queries::ArchiveValuesOnly;
use crate::catalog_query_session;
use crate::catalog_read::original;
use crate::export_diagnostic::{ExportDiagnosticCode, ExportDiagnosticStage};
use crate::export_entry_ledger::{ArchiveEntryObservation, EntryOperation};
use crate::export_health_entries;
use crate::starmap_index::Index;
use crate::starmap_walk::{PlacementTable, SelectedPlacementRows};
use crate::{CatalogError, HealthText, StarmapTraversalBudget};

/// Winning physical paths and candidates observed in Archive order within each system.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct ContainerSystemRootValues {
    /// Build of the watched Archive.
    pub build: Option<Build>,
    /// Observed choices in canonical system order, including ambiguous groups.
    pub roots: Vec<ContainerSystemRoot>,
    /// Source and dependency checks skipped for this survey.
    pub evidence: EvidenceStatus,
}

/// A failed descriptor, companion or selection operation in a Starmap traversal.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PlacementEntryFailure {
    /// Physical Archive Entry index, if a candidate was available.
    pub entry_index: Option<usize>,
    /// Member index inside the container, for nested Entries.
    pub container_entry_index: Option<usize>,
    /// Physical Entry path or the unresolved selector.
    pub path: HealthText,
    /// Attempted operation.
    pub operation: EntryOperation,
    /// Failure stage of that operation.
    pub stage: ExportDiagnosticStage,
    /// Original diagnostic classification.
    pub code: ExportDiagnosticCode,
}

/// Physical outcomes of a system traversal without coverage or attribution.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct PlacementObservations {
    /// Requested physical Entry or the root currently being visited.
    pub root_entry_index: u32,
    /// Physical selection outcome.
    pub root: ContainerRootStatus,
    /// Distinct descriptor reads attempted within this root.
    pub attempted_descriptors: usize,
    /// Distinct failed operations, including descriptors outside the visited routes.
    pub failed_entries: Vec<PlacementEntryFailure>,
    /// Occurrences whose body could not be opened or parsed.
    pub unreadable_containers: usize,
    /// Occurrences without a matching target in the observed directory.
    pub missing_containers: usize,
    /// Invalid or stopped Child placement operations.
    pub malformed_children: usize,
    /// Whether the placement allowance stopped this traversal.
    pub placement_budget_exhausted: bool,
    /// Source and dependency checks skipped for this root.
    pub evidence: EvidenceStatus,
}

impl PlacementEntryFailure {
    pub(super) fn collect(
        entries: Vec<ArchiveEntryObservation>,
    ) -> Result<Vec<Self>, CatalogError> {
        Ok(export_health_entries::distinct_operations(entries)?
            .into_iter()
            .filter(|source| source.disposition.failed())
            .map(|source| {
                let (stage, code) = export_health_entries::failure_diagnosis(&source);
                Self {
                    entry_index: source.entry_index,
                    container_entry_index: source.container_entry_index,
                    path: source.path,
                    operation: source.operation,
                    stage,
                    code,
                }
            })
            .collect())
    }
}

impl PlacementObservations {
    pub(super) fn from_root(root_entry_index: u32, read: RootRead) -> Result<Self, CatalogError> {
        Ok(Self {
            root_entry_index,
            root: read.status,
            attempted_descriptors: read.attempted_descriptors,
            failed_entries: PlacementEntryFailure::collect(read.observations.entries)?,
            unreadable_containers: read.system.unreadable,
            missing_containers: read.system.missing,
            malformed_children: read.system.malformed,
            placement_budget_exhausted: read.system.placement_budget_exhausted,
            evidence: EvidenceStatus::Unassessed,
        })
    }
}

/// Resolved and unresolved occurrences from one selected root.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct ContainerPlacementValues {
    /// Build of the watched Archive.
    pub build: Option<Build>,
    /// Physical selection and traversal outcomes.
    pub observations: PlacementObservations,
    /// Child ordinals of the requested occurrence.
    pub child_node_indices: Option<Vec<u32>>,
    /// External document steps of the exact occurrence.
    pub external_child_step_indices: Option<Vec<usize>>,
    /// Resolved occurrences in traversal order.
    pub container_instances: Vec<ContainerInstance>,
    /// Original links to unresolved targets.
    pub unresolved_container_links: Vec<UnresolvedContainerLink>,
    /// Observed descriptors in physical container order.
    pub location_physics_grids: Vec<Arc<LocationPhysicsGrid>>,
    /// Whether any selected occurrence had an unreadable grid declaration.
    pub unreadable_grids: bool,
    /// Source and dependency checks skipped for this result.
    pub evidence: EvidenceStatus,
}

/// Authored locations and their companions from one selected root.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct LocationPlacementValues {
    /// Build of the watched Archive.
    pub build: Option<Build>,
    /// Physical selection and traversal outcomes.
    pub observations: PlacementObservations,
    /// Child ordinals of the requested occurrence.
    pub child_node_indices: Option<Vec<u32>>,
    /// External document steps of the exact occurrence.
    pub external_child_step_indices: Option<Vec<usize>>,
    /// Locations in original traversal order.
    pub location_instances: Vec<LocationInstance>,
    /// Source and dependency checks skipped for this result.
    pub evidence: EvidenceStatus,
}

impl ArchiveValuesOnly<'_> {
    /// Enumerates the original system roots and their physical candidates.
    ///
    /// # Errors
    /// Returns input, Archive mutation or cancellation errors.
    pub fn read_container_system_roots(
        &self,
        cancel: Option<&CancelToken>,
    ) -> Result<ContainerSystemRootValues, CatalogError> {
        catalog_query_session::checkpoint(cancel)?;
        let watch = ArchiveWatch::new(self.archive);
        let index = Index::new(self.archive);
        let choices = system_roots::choose_roots(&index, cancel)?;
        let inventory = roots(self.archive, &index, &choices, cancel)?;
        watch.check()?;
        catalog_query_session::checkpoint(cancel)?;
        Ok(inventory)
    }

    /// Reads the selected containers, unresolved links and physical grids.
    ///
    /// # Errors
    /// Returns input, Archive mutation or cancellation errors.
    pub fn read_container_placements(
        &self,
        selection: ContainerPlacementSelection<'_>,
        budget: StarmapTraversalBudget,
        cancel: Option<&CancelToken>,
    ) -> Result<ContainerPlacementValues, CatalogError> {
        let (observations, rows) =
            self.placement_rows(selection, budget, cancel, PlacementTable::Containers)?;
        Ok(ContainerPlacementValues {
            build: self.archive.build().cloned(),
            observations,
            child_node_indices: rows.child_node_indices,
            external_child_step_indices: rows.external_child_step_indices,
            container_instances: rows.instances,
            unresolved_container_links: rows.unresolved,
            unreadable_grids: rows.location_physics.unavailable,
            location_physics_grids: rows.location_physics.into_rows(),
            evidence: EvidenceStatus::Unassessed,
        })
    }

    /// Reads authored location occurrences and their original companions.
    ///
    /// # Errors
    /// Returns input, Archive mutation or cancellation errors.
    pub fn read_location_instances(
        &self,
        selection: ContainerPlacementSelection<'_>,
        budget: StarmapTraversalBudget,
        cancel: Option<&CancelToken>,
    ) -> Result<LocationPlacementValues, CatalogError> {
        let (observations, rows) =
            self.placement_rows(selection, budget, cancel, PlacementTable::Locations)?;
        Ok(LocationPlacementValues {
            build: self.archive.build().cloned(),
            observations,
            child_node_indices: rows.child_node_indices,
            external_child_step_indices: rows.external_child_step_indices,
            location_instances: rows.location_instances,
            evidence: EvidenceStatus::Unassessed,
        })
    }

    /// Reads one physical descriptor and its grid without field attribution.
    ///
    /// # Errors
    /// Returns input, Archive mutation or cancellation errors.
    pub fn read_location_physics_descriptor(
        &self,
        selection: LocationPhysicsDescriptorSelection,
        cancel: Option<&CancelToken>,
    ) -> Result<LocationPhysicsDescriptorValues, CatalogError> {
        crate::location_physics::read_descriptor_values(self.archive, selection, cancel)
    }

    fn placement_rows(
        &self,
        selection: ContainerPlacementSelection<'_>,
        budget: StarmapTraversalBudget,
        cancel: Option<&CancelToken>,
        table: PlacementTable,
    ) -> Result<(PlacementObservations, SelectedPlacementRows), CatalogError> {
        catalog_query_session::checkpoint(cancel)?;
        let watch = ArchiveWatch::new(self.archive);
        let (root, mut rows) = selection.selected_rows(table);
        original::with_entry_values(self.archive, |capture| {
            let read =
                super::read_selected(self.archive, root, budget, cancel, capture, &mut rows)?;
            let observations = PlacementObservations::from_root(root, read)?;
            catalog_query_session::checkpoint(cancel)?;
            watch.check()?;
            Ok((observations, rows))
        })
    }
}

pub(super) fn roots(
    archive: &Archive,
    index: &Index<'_>,
    choices: &[RootChoice<'_>],
    cancel: Option<&CancelToken>,
) -> Result<ContainerSystemRootValues, CatalogError> {
    original::with_entry_values(archive, |capture| {
        let roots = system_roots::collect(capture, archive, index, choices, (&[], false), cancel)?;
        Ok(ContainerSystemRootValues {
            build: archive.build().cloned(),
            roots,
            evidence: EvidenceStatus::Unassessed,
        })
    })
}
