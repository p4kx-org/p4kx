// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::sync::Arc;

use p4kx_extraction::{Archive, ArchiveWatch, CancelToken, EvidenceMode, EvidenceStatus};

use super::container_visit;
use super::{
    ContainerInstance, ContainerPlacementRowCounts, ContainerSystemRootValues, LocationInstance,
    LocationPhysicsGrid, PlacementObservations, RootRead, UnresolvedContainerLink, location_visit,
    placement_values, system_roots,
};
use crate::catalog_queries::ArchiveValuesOnly;
use crate::catalog_query_session;
use crate::catalog_read::original;
use crate::starmap_index::Index;
use crate::starmap_parse::DescriptorScope;
use crate::starmap_walk::{ContainerPlacementSink, PlacementRows};
use crate::{CatalogError, StarmapTraversalBudget};

/// One occurrence, unresolved link or physical root completion from a values-only visit.
#[derive(Debug)]
#[non_exhaustive]
pub enum ContainerPlacementValueEvent<'visit> {
    /// The next resolved occurrence.
    Instance(&'visit ContainerInstance),
    /// The next authored link with an unresolved target.
    UnresolvedLink(&'visit UnresolvedContainerLink),
    /// Observed outcomes for the preceding root.
    RootCompleted(&'visit ContainerPlacementRootValues),
}

struct ValueSink<'visit> {
    callback: &'visit mut dyn FnMut(ContainerPlacementValueEvent<'_>) -> Result<(), CatalogError>,
}

impl ContainerPlacementSink for ValueSink<'_> {
    fn instance(&mut self, row: &ContainerInstance) -> Result<(), CatalogError> {
        (self.callback)(ContainerPlacementValueEvent::Instance(row))
    }

    fn unresolved(&mut self, row: &UnresolvedContainerLink) -> Result<(), CatalogError> {
        (self.callback)(ContainerPlacementValueEvent::UnresolvedLink(row))
    }
}

/// Completion of one physical root during a values-only container visit.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct ContainerPlacementRootValues {
    /// Physical selection and traversal outcomes.
    pub observations: PlacementObservations,
    /// Number of emitted occurrences and unresolved links.
    pub rows: ContainerPlacementRowCounts,
}

/// Observed counts and directory choices after a values-only container visit.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct ContainerPlacementValueVisit {
    /// Physical system choices, including ambiguous groups.
    pub root_inventory: ContainerSystemRootValues,
    /// Roots for which a completion event was sent.
    pub visited_roots: usize,
    /// Occurrences and links delivered to the visitor.
    pub rows: ContainerPlacementRowCounts,
    /// Source and dependency checks skipped for this visit.
    pub evidence: EvidenceStatus,
}

/// Physical outcomes of a values-only location visit.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct LocationPlacementValueVisit {
    /// Physical system choices, including ambiguous groups.
    pub root_inventory: ContainerSystemRootValues,
    /// Observed traversal outcomes in system order.
    pub roots: Vec<PlacementObservations>,
    /// Number of authored locations passed to the visitor.
    pub instances: usize,
    /// Distinct observed grid descriptors in physical container order.
    pub location_physics_grids: Vec<Arc<LocationPhysicsGrid>>,
    /// Whether a reached descriptor had an unreadable grid declaration.
    pub unreadable_grids: bool,
    /// Source and dependency checks skipped for this visit.
    pub evidence: EvidenceStatus,
}

impl ArchiveValuesOnly<'_> {
    /// Streams all resolved occurrences and unresolved links in system and Child order.
    ///
    /// # Errors
    /// Returns input, Archive mutation, cancellation or visitor errors.
    pub fn visit_container_placements(
        &self,
        cancel: Option<&CancelToken>,
        mut visit: impl FnMut(ContainerPlacementValueEvent<'_>) -> Result<(), CatalogError>,
    ) -> Result<ContainerPlacementValueVisit, CatalogError> {
        let mut visited_roots = 0;
        let mut rows = ContainerPlacementRowCounts::default();
        let mut sink = ValueSink {
            callback: &mut visit,
        };
        let root_inventory = self.visit_systems(cancel, |root| {
            let read = root.walk(
                DescriptorScope::ContainerRows(EvidenceMode::ValuesOnly),
                PlacementRows::ContainerVisitor(&mut sink),
            )?;
            let observed = read.system.visited_container_rows;
            rows = rows.add(observed)?;
            visited_roots = container_visit::add_count(visited_roots, 1)?;
            (sink.callback)(ContainerPlacementValueEvent::RootCompleted(
                &ContainerPlacementRootValues {
                    observations: PlacementObservations::from_root(root.entry, read)?,
                    rows: observed,
                },
            ))
        })?;
        Ok(ContainerPlacementValueVisit {
            root_inventory,
            visited_roots,
            rows,
            evidence: EvidenceStatus::Unassessed,
        })
    }

    /// Streams authored locations and collects distinct physical grid descriptors.
    ///
    /// # Errors
    /// Returns input, Archive mutation, cancellation or visitor errors.
    pub fn visit_location_placements(
        &self,
        cancel: Option<&CancelToken>,
        mut visit: impl FnMut(&LocationInstance) -> Result<(), CatalogError>,
    ) -> Result<LocationPlacementValueVisit, CatalogError> {
        let mut roots = Vec::new();
        let mut instances = 0;
        let mut grids = BTreeMap::new();
        let mut unreadable_grids = false;
        let root_inventory = self.visit_systems(cancel, |root| {
            let mut read = root.walk(
                DescriptorScope::LocationRows(EvidenceMode::ValuesOnly),
                PlacementRows::LocationVisitor(&mut |row| {
                    visit(row)?;
                    instances = container_visit::add_count(instances, 1)?;
                    Ok(())
                }),
            )?;
            let observed = std::mem::take(&mut read.system.location_physics);
            roots.push(PlacementObservations::from_root(root.entry, read)?);
            unreadable_grids |= observed.unavailable;
            location_visit::merge_grids(&mut grids, observed)
        })?;
        Ok(LocationPlacementValueVisit {
            root_inventory,
            roots,
            instances,
            location_physics_grids: grids.into_values().collect(),
            unreadable_grids,
            evidence: EvidenceStatus::Unassessed,
        })
    }

    fn visit_systems(
        &self,
        cancel: Option<&CancelToken>,
        mut visit: impl FnMut(SystemRoot<'_>) -> Result<(), CatalogError>,
    ) -> Result<ContainerSystemRootValues, CatalogError> {
        catalog_query_session::checkpoint(cancel)?;
        let watch = ArchiveWatch::new(self.archive);
        let index = Index::new(self.archive);
        let choices = system_roots::choose_roots(&index, cancel)?;
        let inventory = placement_values::roots(self.archive, &index, &choices, cancel)?;
        container_visit::for_each_root(
            &choices,
            &inventory.roots,
            cancel,
            |choice, position, entry| {
                visit(SystemRoot {
                    archive: self.archive,
                    index: &index,
                    entry,
                    name: &choice.system,
                    position,
                    cancel,
                    watch: &watch,
                })
            },
        )?;
        watch.check()?;
        Ok(inventory)
    }
}

struct SystemRoot<'read> {
    archive: &'read Archive,
    index: &'read Index<'read>,
    entry: u32,
    name: &'read Arc<str>,
    position: usize,
    cancel: Option<&'read CancelToken>,
    watch: &'read ArchiveWatch,
}

impl SystemRoot<'_> {
    fn walk(
        &self,
        scope: DescriptorScope,
        rows: PlacementRows<'_>,
    ) -> Result<RootRead, CatalogError> {
        original::with_entry_values(self.archive, |capture| {
            let read = super::read_root(
                self.archive,
                self.index,
                capture,
                self.cancel,
                StarmapTraversalBudget::new(),
                (self.name, self.position),
                (scope, rows),
            )?;
            catalog_query_session::checkpoint(self.cancel)?;
            self.watch.check()?;
            Ok(read)
        })
    }
}
