// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::sync::Arc;

use p4kx_extraction::{Archive, CancelToken, EvidenceMode, SourceInventory};

use super::container_visit::{self, RootOutput, RootRead};
use super::{
    ContainerPlacementRootCoverage, ContainerSystemRootInventory, DatasetAvailability,
    LocationInstance, LocationPhysicsGrid, PhysicalEntryRef,
};
use crate::location_physics::GridObservations;
use crate::starmap_parse::DescriptorScope;
use crate::starmap_walk::PlacementRows;
use crate::{CatalogError, ExportAccountingError};

/// Coverage for one traversal of a physical system root.
#[derive(Debug)]
#[non_exhaustive]
pub struct LocationPlacementRootVisit {
    /// Physical system root Entry index.
    pub root_entry_index: u32,
    /// Original route and descriptor coverage.
    pub coverage: ContainerPlacementRootCoverage,
    /// Whether each reached physical descriptor had a decidable grid declaration.
    pub grids_complete: bool,
    /// Empty source and use registers for this marker-only visit.
    pub source_inventory: SourceInventory,
}

/// Location traversal coverage and distinct physical grids in canonical container order.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct LocationPlacementVisitSummary {
    /// Original system root directory choices.
    pub root_inventory: ContainerSystemRootInventory,
    /// Completed physical roots in traversal order.
    pub roots: Vec<LocationPlacementRootVisit>,
    /// Availability of the location instance table.
    pub availability: DatasetAvailability,
    /// Number of location occurrences passed to the visitor.
    pub instances: usize,
    /// Availability of the location physics table.
    pub location_physics_availability: DatasetAvailability,
    /// One descriptor per physical container across all routes and systems.
    pub location_physics_grids: Vec<Arc<LocationPhysicsGrid>>,
}

impl LocationPlacementVisitSummary {
    /// Whether all reachable routes and grid declarations have conclusive coverage.
    /// An unavailable empty grid table prevents completion even when a missing Child is verified.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.root_inventory.is_complete()
            && !matches!(
                self.location_physics_availability,
                DatasetAvailability::Unavailable
            )
            && self.roots.len() == self.root_inventory.roots.len()
            && self
                .roots
                .iter()
                .all(|root| root.coverage.is_complete() && root.grids_complete)
    }
}

/// Visits every authored location occurrence in canonical system and Child order.
/// Commit output only after checking the returned coverage and grid availability.
///
/// # Errors
/// Returns input, evidence, Archive mutation, visitor or cancellation errors.
pub fn visit_location_placements(
    archive: &Archive,
    cancel: Option<&CancelToken>,
    mut visit: impl FnMut(&LocationInstance) -> Result<(), CatalogError>,
) -> Result<LocationPlacementVisitSummary, CatalogError> {
    let mut instances = 0_usize;
    let mut output = Locations {
        visit: |row: &LocationInstance| {
            visit(row)?;
            instances = instances
                .checked_add(1)
                .ok_or(ExportAccountingError::CounterOverflow)?;
            Ok(())
        },
        roots: Vec::new(),
        grids: BTreeMap::new(),
    };
    let inventory = container_visit::visit_roots(archive, cancel, &mut output)?;
    let Locations { roots, grids, .. } = output;
    let known_absence = inventory.is_complete()
        && roots.iter().all(|root| {
            root.coverage.is_complete()
                && root.coverage.verified_missing_containers == 0
                && root.grids_complete
        });
    Ok(LocationPlacementVisitSummary {
        availability: container_visit::availability(&inventory),
        root_inventory: inventory,
        roots,
        instances,
        location_physics_availability: DatasetAvailability::from_observation(
            known_absence,
            !grids.is_empty(),
        ),
        location_physics_grids: grids.into_values().collect(),
    })
}

struct Locations<Visit> {
    visit: Visit,
    roots: Vec<LocationPlacementRootVisit>,
    grids: BTreeMap<PhysicalEntryRef, Arc<LocationPhysicsGrid>>,
}

impl<Visit: FnMut(&LocationInstance) -> Result<(), CatalogError>> RootOutput for Locations<Visit> {
    const SCOPE: DescriptorScope = DescriptorScope::LocationRows(EvidenceMode::Checked);

    fn rows(&mut self) -> PlacementRows<'_> {
        PlacementRows::LocationVisitor(&mut self.visit)
    }

    fn complete(&mut self, root: RootRead) -> Result<(), CatalogError> {
        let observations = root.read.location_physics;
        self.roots.push(LocationPlacementRootVisit {
            root_entry_index: root.root_entry_index,
            coverage: root.coverage,
            grids_complete: !observations.unavailable,
            source_inventory: root.source_inventory,
        });
        merge_grids(&mut self.grids, observations)
    }
}

pub(super) fn merge_grids(
    grids: &mut BTreeMap<PhysicalEntryRef, Arc<LocationPhysicsGrid>>,
    observations: GridObservations,
) -> Result<(), CatalogError> {
    for grid in observations.into_rows() {
        let owner = grid
            .container
            .value()
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        match grids.entry(owner.clone()) {
            Entry::Vacant(slot) => {
                slot.insert(grid);
            }
            // Separate system reads can reopen the same physical descriptor.
            Entry::Occupied(slot) if slot.get().descriptor.value() == grid.descriptor.value() => {}
            Entry::Occupied(_) => {
                return Err(ExportAccountingError::ConflictingSourceDatum.into());
            }
        }
    }
    Ok(())
}
