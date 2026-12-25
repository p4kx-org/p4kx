// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective access to canonical container occurrences and unresolved links.

use std::sync::Arc;

use p4kx_extraction::{
    Archive, ArchiveWatch, Build, CancelToken, EvidenceMode, ProvenanceMode, SourceInventory,
};

use crate::catalog_query_session::checkpoint;
use crate::catalog_read::original::{EntryCapture, with_entry_capture_mode};
use crate::export_archive_health;
use crate::export_ledger::ExportLedger;
use crate::starmap_containers::unique_system_roots;
use crate::starmap_index::{self, Index};
use crate::starmap_parse::{self, DescriptorScope, Read};
use crate::starmap_walk::{
    PlacementRows, PlacementTable, SelectedPlacementRows, System, SystemRead,
};
use crate::{CatalogError, StarmapTraversalBudget};

#[path = "starmap_definition_query.rs"]
mod definitions;

#[path = "starmap_placement_coverage.rs"]
mod coverage;

#[path = "location_inventory_index.rs"]
mod inventory_index;

pub use inventory_index::{InventoryRoute, LocationInventoryIndex};

#[path = "location_inventory_query.rs"]
mod location_inventories;

#[path = "starmap_location_hierarchy.rs"]
mod hierarchy;
pub use hierarchy::{LocationAncestors, LocationChainStatus, LocationHierarchy};

#[path = "starmap_location_query.rs"]
mod locations;

#[path = "starmap_jump_inventory_query.rs"]
mod jump_inventory;

#[path = "starmap_object_placement_query.rs"]
mod object_placements;

#[path = "starmap_object_placement_values.rs"]
mod object_values;

#[path = "starmap_system_root_inventory.rs"]
mod system_roots;

#[path = "starmap_container_placement_visit.rs"]
mod container_visit;

#[path = "starmap_placement_values.rs"]
mod placement_values;
pub use placement_values::{
    ContainerPlacementValues, ContainerSystemRootValues, LocationPlacementValues,
    PlacementEntryFailure, PlacementObservations,
};

#[path = "starmap_placement_value_visits.rs"]
mod value_visits;
pub use value_visits::{
    ContainerPlacementRootValues, ContainerPlacementValueEvent, ContainerPlacementValueVisit,
    LocationPlacementValueVisit,
};

#[path = "starmap_location_placement_visit.rs"]
mod location_visit;

pub use location_visit::{
    LocationPlacementRootVisit, LocationPlacementVisitSummary, visit_location_placements,
};

pub use crate::catalog_projections::JumpConnection;
pub use crate::catalog_read::original::{PhysicalEntryRef, SourcedXmlAttribute};
pub use crate::catalog_table::DatasetAvailability;
pub use crate::catalog_v3::starmap_placement::StarmapPlacement;
pub use crate::export_entry_counts::ExportEntryCounts;
pub use crate::guid_text::CatalogGuid;
pub use crate::location_physics::{
    LocationPhysicsDeclaration, LocationPhysicsDescriptorSelection,
    LocationPhysicsDescriptorSnapshot, LocationPhysicsDescriptorStatus,
    LocationPhysicsDescriptorValues, LocationPhysicsFields, LocationPhysicsGrid,
    LocationPhysicsGridControls, LocationVoxelTarget, read_location_physics_descriptor,
};
pub use crate::starmap_containers::instance::{ContainerInstance, ContainerInstanceKey};
pub use crate::starmap_containers::jump_endpoint::JumpEndpoint;
pub use crate::starmap_containers::unresolved::{
    ContainerTargetReadStatus, ContainerTargetStatus, UnresolvedChild, UnresolvedContainerLink,
};
pub use crate::starmap_parse::entxml::{NavigationLink, NavigationPoint, NavigationStatus};
pub use coverage::{ContainerPlacementCoverage, ContainerRootStatus, ContainerTraversalStatus};
pub use definitions::{
    ArMarkerConfiguration, DisplayFields, NavigationData, NavigationRecord, NavigationSettings,
    NavigationTargetValues, NavigationTargets, NavigationType, ObjectNavigation, ObjectText,
    RadarProperties, RadarRoomParams, StarmapAmenityDefinition, StarmapAssetManager,
    StarmapAsteroidRing, StarmapDefinitionFamily, StarmapDefinitionRows,
    StarmapDefinitionSelection, StarmapDefinitionSnapshot, StarmapDefinitionValues,
    StarmapLocation, StarmapObjectDefinition, StarmapObjectLinks, StarmapObjectOwned,
    StarmapPresetDefinition, StarmapQuantumTravel, StarmapTypeDefinition, VisibilityFields,
    read_navigation_targets, read_navigation_targets_from, with_starmap_definitions,
    with_starmap_definitions_from,
};

pub use crate::catalog_v3::location_inventory_definition::{
    InventoryLocation, InventoryLocationRedirect, LocationInventory,
};
pub use jump_inventory::{
    JumpConnectionInventory, JumpInventoryCoverage, JumpInventorySnapshot, JumpInventoryValues,
    read_jump_inventory,
};
pub use location_inventories::{
    LocationInventorySnapshot, LocationInventoryValues, with_location_inventories,
    with_location_inventories_from,
};
pub use locations::{
    AreaEntity, ChildLocation, EntXmlCandidate, EntXmlDocument, EntXmlLink, HarvestableComponent,
    HcdAttribute, HcdDocument, HcdLink, HcdSelectionFailure, LocationAttribute, LocationInstance,
    LocationMetadataElement, LocationPlacementSnapshot, LocationTag, read_location_instances,
};
pub use object_placements::{
    StarmapObjectPlacement, StarmapObjectPlacementCoverage, StarmapObjectPlacementSnapshot,
    StarmapObjectPlacementStatus, StarmapObjectPlacementsSnapshot, read_starmap_object_placement,
    read_starmap_object_placements,
};
pub use object_values::{
    StarmapObjectPlacementObservations, StarmapObjectPlacementValues, StarmapObjectPlacementsValues,
};

pub use container_visit::{
    ContainerPlacementEvent, ContainerPlacementRootCoverage, ContainerPlacementRootVisit,
    ContainerPlacementRowCounts, ContainerPlacementVisitSummary, visit_container_placements,
};
pub use system_roots::{
    ContainerSystemRoot, ContainerSystemRootInventory, read_container_system_roots,
};

/// A canonical physical system root or a Child route within it.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum ContainerPlacementSelection<'route> {
    /// Every occurrence reached from one canonical original system root.
    SystemRoot(u32),
    /// All occurrences sharing the complete ordered Child ordinal sequence.
    Occurrence {
        /// Original physical system root Entry index.
        root_entry_index: u32,
        /// Document-local Child XML ordinals in root-to-leaf order.
        child_node_indices: &'route [u32],
    },
    /// One physical occurrence identified by its Child ordinals and external document steps.
    ExactOccurrence {
        /// Original physical system root Entry index.
        root_entry_index: u32,
        /// Document-local Child XML ordinals in root-to-leaf order.
        child_node_indices: &'route [u32],
        /// Sorted zero-based positions at which traversal entered an external document.
        external_child_step_indices: &'route [usize],
    },
}

impl ContainerPlacementSelection<'_> {
    fn selected_rows(self, table: PlacementTable) -> (u32, SelectedPlacementRows) {
        match self {
            Self::SystemRoot(root) => (root, SelectedPlacementRows::new(table, None, None)),
            Self::Occurrence {
                root_entry_index,
                child_node_indices,
            } => (
                root_entry_index,
                SelectedPlacementRows::new(table, Some(child_node_indices.to_vec()), None),
            ),
            Self::ExactOccurrence {
                root_entry_index,
                child_node_indices,
                external_child_step_indices,
            } => (
                root_entry_index,
                SelectedPlacementRows::new(
                    table,
                    Some(child_node_indices.to_vec()),
                    Some(external_child_step_indices.to_vec()),
                ),
            ),
        }
    }
}

/// Canonical container tables for one physically selected system and optional occurrence route.
#[derive(Debug)]
#[non_exhaustive]
pub struct ContainerPlacementSnapshot {
    /// Build metadata present in the watched Archive.
    pub build: Option<Build>,
    /// Requested physical system root Entry index.
    pub root_entry_index: u32,
    /// Requested Child ordinals when the query selected an occurrence route.
    pub child_node_indices: Option<Vec<u32>>,
    /// Requested external document step positions for an exact occurrence selection.
    pub external_child_step_indices: Option<Vec<usize>>,
    /// Resolved container rows in original traversal order.
    pub container_instances: Vec<ContainerInstance>,
    /// Unresolved external Child rows in original traversal order.
    pub unresolved_container_links: Vec<UnresolvedContainerLink>,
    /// Presence of location grids within the admitted and selected source scope.
    pub location_physics_availability: DatasetAvailability,
    /// Physical descriptors joined to exact route rows by their container reference.
    pub location_physics_grids: Vec<Arc<LocationPhysicsGrid>>,
    /// Measured coverage of the selected descriptor graph and traversal.
    pub coverage: ContainerPlacementCoverage,
    /// Empty source and use registers for the marker-only read.
    pub source_inventory: SourceInventory,
}

#[path = "starmap_container_query.rs"]
mod container_query;

pub use container_query::read_container_placements;

pub(super) struct SelectedPlacementRead {
    pub(super) root_entry_index: u32,
    pub(super) rows: SelectedPlacementRows,
    pub(super) coverage: ContainerPlacementCoverage,
    pub(super) source_inventory: SourceInventory,
}

pub(super) fn read_placements(
    archive: &Archive,
    selection: ContainerPlacementSelection<'_>,
    budget: StarmapTraversalBudget,
    cancel: Option<&CancelToken>,
    table: PlacementTable,
) -> Result<SelectedPlacementRead, CatalogError> {
    checkpoint(cancel)?;
    let watch = ArchiveWatch::new(archive);
    let (root_entry_index, mut rows) = selection.selected_rows(table);
    with_entry_capture_mode(archive, ProvenanceMode::MarkersOnly, |capture| {
        let selected = read_selected(
            archive,
            root_entry_index,
            budget,
            cancel,
            capture,
            &mut rows,
        )?;
        let coverage = ContainerPlacementCoverage::measure(
            selected.status,
            export_archive_health::inventory(archive).is_none(),
            selected.attempted_descriptors,
            &selected.system,
            selected.observations,
        )?;
        checkpoint(cancel)?;
        let source_inventory = capture.source_uses().freeze()?;
        watch.check()?;
        Ok(SelectedPlacementRead {
            root_entry_index,
            rows,
            coverage,
            source_inventory,
        })
    })
}

fn read_selected(
    archive: &Archive,
    root_entry_index: u32,
    budget: StarmapTraversalBudget,
    cancel: Option<&CancelToken>,
    capture: &EntryCapture<'_>,
    rows: &mut SelectedPlacementRows,
) -> Result<RootRead, CatalogError> {
    let index = Index::new(archive);
    let mode = capture.source_uses().evidence_mode();
    let mut ledger = ExportLedger::for_entry_reads(mode);
    if mode == EvidenceMode::Checked {
        capture
            .source_uses()
            .observe_root_directory_paths(archive)?;
    }
    let Some(root_candidate) = candidate(&index, root_entry_index) else {
        let root = if export_archive_health::inventory(archive).is_none() {
            ContainerRootStatus::Absent
        } else {
            ContainerRootStatus::Unavailable
        };
        return Ok(RootRead::empty(root, ledger));
    };
    let admitted =
        unique_system_roots(archive, &index, capture, vec![root_candidate], &mut ledger)?;
    let [(name, position)] = admitted.as_slice() else {
        return Ok(RootRead::empty(ContainerRootStatus::Ambiguous, ledger));
    };
    let scope = match rows.table {
        PlacementTable::Containers => DescriptorScope::ContainerPlacements(mode),
        PlacementTable::Locations => DescriptorScope::LocationPlacements(mode),
    };
    let mut read = read_root(
        archive,
        &index,
        capture,
        cancel,
        budget,
        (name, *position),
        (scope, PlacementRows::Selected(rows)),
    )?;
    rows.location_physics = std::mem::take(&mut read.system.location_physics);
    Ok(read)
}

struct RootRead {
    status: ContainerRootStatus,
    attempted_descriptors: usize,
    system: SystemRead,
    observations: ExportLedger,
}

impl RootRead {
    fn empty(status: ContainerRootStatus, observations: ExportLedger) -> Self {
        Self {
            status,
            observations,
            attempted_descriptors: 0,
            system: SystemRead::default(),
        }
    }
}

fn read_root(
    archive: &Archive,
    index: &Index<'_>,
    capture: &EntryCapture<'_>,
    cancel: Option<&CancelToken>,
    budget: StarmapTraversalBudget,
    (name, position): (&Arc<str>, usize),
    (scope, rows): (DescriptorScope, PlacementRows<'_>),
) -> Result<RootRead, CatalogError> {
    let Read {
        bodies,
        ledger: observations,
        ..
    } = starmap_parse::read_all_scoped(
        archive,
        index,
        &[position],
        cancel,
        (budget.source_children, scope),
        capture,
    )?;
    checkpoint(cancel)?;
    let system = System::run_with_output(
        index,
        &bodies,
        name,
        position,
        cancel,
        budget,
        (archive, capture, None, rows),
    )?;
    Ok(RootRead {
        status: ContainerRootStatus::Selected,
        attempted_descriptors: bodies.len(),
        system,
        observations,
    })
}

fn candidate(index: &Index<'_>, requested: u32) -> Option<(Arc<str>, usize)> {
    let requested = usize::try_from(requested).ok()?;
    let entry = index
        .entries
        .iter()
        .find(|entry| entry.index() == requested)?;
    let requested_path = starmap_index::key(entry.path());
    index.systems().into_iter().find(|(_, position)| {
        index
            .entries
            .get(*position)
            .is_some_and(|candidate| starmap_index::key(candidate.path()) == requested_path)
    })
}
