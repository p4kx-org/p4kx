// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::starmap_containers::instance::ContainerInstance;
use crate::starmap_containers::location_instance::LocationInstance;
use crate::starmap_containers::proof::PlacementStep;
use crate::starmap_containers::unresolved::UnresolvedContainerLink;

#[derive(Clone, Copy)]
pub(crate) enum PlacementTable {
    Containers,
    Locations,
}

pub(crate) struct SelectedPlacementRows {
    pub(crate) table: PlacementTable,
    pub(crate) child_node_indices: Option<Vec<u32>>,
    pub(crate) external_child_step_indices: Option<Vec<usize>>,
    pub(crate) instances: Vec<ContainerInstance>,
    pub(crate) unresolved: Vec<UnresolvedContainerLink>,
    pub(crate) location_instances: Vec<LocationInstance>,
    pub(crate) location_physics: crate::location_physics::GridObservations,
}

impl SelectedPlacementRows {
    pub(crate) fn new(
        table: PlacementTable,
        child_node_indices: Option<Vec<u32>>,
        external_child_step_indices: Option<Vec<usize>>,
    ) -> Self {
        Self {
            child_node_indices,
            table,
            external_child_step_indices,
            instances: Vec::new(),
            unresolved: Vec::new(),
            location_instances: Vec::new(),
            location_physics: crate::location_physics::GridObservations::default(),
        }
    }

    pub(super) fn matches(&self, route: Option<&PlacementStep>) -> bool {
        let Some(indices) = &self.child_node_indices else {
            return true;
        };
        let steps = || route.into_iter().flat_map(PlacementStep::steps);
        steps()
            .map(PlacementStep::child_index)
            .eq(indices.iter().copied().rev())
            && self
                .external_child_step_indices
                .as_ref()
                .is_none_or(|expected| {
                    (0..indices.len())
                        .rev()
                        .zip(steps())
                        .filter_map(|(index, step)| step.via.as_ref().map(|_| index))
                        .eq(expected.iter().copied().rev())
                })
    }
}
