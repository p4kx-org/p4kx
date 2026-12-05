// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;

use p4kx_extraction::SourceValueState;

use super::{ContainerInstanceKey, LocationInstance, LocationPlacementSnapshot};

/// Exact occurrence lookup for walking typed parent locations within one snapshot.
#[derive(Debug)]
pub struct LocationHierarchy<'a> {
    by_route: HashMap<&'a ContainerInstanceKey, Option<&'a LocationInstance>>,
}

/// Why a parent walk stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum LocationChainStatus {
    /// Reached a location with no typed parent.
    Complete,
    /// A referenced parent is absent from this selection.
    Missing,
    /// Multiple rows occupy the same exact parent route.
    Ambiguous,
    /// The parent field is unreadable or the route fails to ascend.
    Invalid,
}

/// Known ancestors, nearest first, with an explicit stopping condition.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct LocationAncestors<'a> {
    /// Typed parents, including authored cluster and sector declarations.
    pub rows: Vec<&'a LocationInstance>,
    /// Whether the walk reached the top of the typed hierarchy.
    pub status: LocationChainStatus,
}

impl LocationPlacementSnapshot {
    /// Indexes the selected rows by physical occurrence for repeated ancestor queries.
    #[must_use]
    pub fn hierarchy(&self) -> LocationHierarchy<'_> {
        LocationHierarchy::new(&self.location_instances)
    }
}

impl<'a> LocationHierarchy<'a> {
    /// Indexes rows from one Archive, including a partial route selection.
    #[must_use]
    pub fn new(rows: &'a [LocationInstance]) -> Self {
        let mut by_route = HashMap::with_capacity(rows.len());
        for row in rows {
            if let Some(key) = row.instance_id().value() {
                by_route
                    .entry(key)
                    .and_modify(|slot| *slot = None)
                    .or_insert(Some(row));
            }
        }
        Self { by_route }
    }

    /// Follows exact parent references, preserving the known prefix on incomplete walks.
    pub fn ancestors(&self, row: &'a LocationInstance) -> LocationAncestors<'a> {
        let mut rows = Vec::new();
        let mut current = row;
        let status = loop {
            let parent = current.parent_location_id();
            if parent.state() == SourceValueState::Absent {
                break LocationChainStatus::Complete;
            }
            let (Some(key), Some(child)) = (parent.value(), current.instance_id().value()) else {
                break LocationChainStatus::Invalid;
            };
            if key.root_entry_index() != child.root_entry_index()
                || key.child_node_indices().len() >= child.child_node_indices().len()
                || !child
                    .child_node_indices()
                    .starts_with(key.child_node_indices())
                || !child
                    .external_child_step_indices()
                    .iter()
                    .copied()
                    .take_while(|&step| step < key.child_node_indices().len())
                    .eq(key.external_child_step_indices().iter().copied())
            {
                break LocationChainStatus::Invalid;
            }
            match self.by_route.get(key) {
                None => break LocationChainStatus::Missing,
                Some(None) => break LocationChainStatus::Ambiguous,
                Some(Some(next)) => current = next,
            }
            rows.push(current);
        };
        LocationAncestors { rows, status }
    }
}
