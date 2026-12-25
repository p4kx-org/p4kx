// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use p4kx_extraction::EvidenceMode;

use super::super::facility_placements;
use crate::catalog_v3::catalog_entity_configurations::{
    self, ResourceTopologyDeclarations, ResourceTopologyKind, read_resource_topology,
};
use crate::catalog_v3::facility_instance::FacilityConfiguration;
use crate::catalog_v3::facility_loadout_placements::{ClassLookup, ClassMembership};
use crate::loadout::alignment::direct::{
    AlignmentDependencyState, ConfigurationOwners, DirectAlignment,
};
use crate::{CatalogError, ExportAccountingError};

type State = AlignmentDependencyState;

/// One physical declaration or class dependency reached by the selected room scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct InteriorCoverageDependency {
    /// Record index in the original DataForge.
    pub record_index: u32,
    /// Outcome of the vehicle-room read at this Record, when consulted.
    pub vehicle_rooms: Option<State>,
    /// Outcome of the item-room read at this Record, when consulted.
    pub item_rooms: Option<State>,
    /// Outcome of the facility-class read at this Record, when consulted.
    pub facility_class: Option<State>,
}

impl InteriorCoverageDependency {
    pub(super) fn is_complete(self) -> bool {
        [self.vehicle_rooms, self.item_rooms, self.facility_class]
            .into_iter()
            .flatten()
            .all(complete)
    }
}

const fn complete(state: State) -> bool {
    matches!(state, State::Complete | State::NotAdmitted)
}

#[derive(Default)]
pub(super) struct RoomReads<'source> {
    pub(super) declarations: ResourceTopologyDeclarations<'source>,
    owners: BTreeMap<u32, RoomRead>,
}

struct RoomRead {
    vehicle: Option<State>,
    item: Option<State>,
    has_rooms: bool,
}

impl<'source> RoomReads<'source> {
    pub(super) fn read(
        &mut self,
        index: u32,
        alignment: &mut DirectAlignment<'source>,
    ) -> Result<bool, CatalogError> {
        let slot = match self.owners.entry(index) {
            Entry::Occupied(slot) => return Ok(slot.get().has_rooms),
            Entry::Vacant(slot) => slot,
        };
        let source = alignment.read_configuration(
            index,
            ConfigurationOwners::Entities,
            |tree, projection, admission, cancel| {
                let vehicle = read_resource_topology(
                    tree,
                    projection,
                    admission,
                    ResourceTopologyKind::VehicleRooms,
                    cancel,
                )?;
                let item = read_resource_topology(
                    tree,
                    projection,
                    admission,
                    ResourceTopologyKind::ItemRooms,
                    cancel,
                )?;
                let states = if projection.original().collects_evidence() {
                    (
                        Some(State::from_scoped_read(&vehicle)),
                        Some(State::from_scoped_read(&item)),
                    )
                } else {
                    let unreadable =
                        catalog_entity_configurations::unreadable_components(tree, cancel)?;
                    (
                        (unreadable || vehicle.has_blocking_notes())
                            .then_some(State::IncompleteProjection),
                        (unreadable || item.has_blocking_notes())
                            .then_some(State::IncompleteProjection),
                    )
                };
                let mut declarations = vehicle.value;
                declarations.extend(item.value);
                Ok((declarations, states.0, states.1))
            },
        )?;
        let read = match source {
            Ok((declarations, vehicle, item)) => {
                let has_rooms = declarations.has_room_declarations();
                self.declarations.extend(declarations);
                RoomRead {
                    vehicle,
                    item,
                    has_rooms,
                }
            }
            Err(state) => RoomRead {
                vehicle: Some(state),
                item: Some(state),
                has_rooms: false,
            },
        };
        Ok(slot.insert(read).has_rooms)
    }
}

pub(super) struct ClassReads<'alignment, 'source> {
    alignment: &'alignment mut DirectAlignment<'source>,
    classes: BTreeMap<u32, (bool, Option<State>)>,
    placement_links: Option<BTreeMap<u32, Vec<FacilityConfiguration>>>,
}

impl<'alignment, 'source> ClassReads<'alignment, 'source> {
    pub(super) fn new(
        alignment: &'alignment mut DirectAlignment<'source>,
        placements: bool,
    ) -> Self {
        Self {
            alignment,
            classes: BTreeMap::new(),
            placement_links: placements.then(BTreeMap::new),
        }
    }
}

impl ClassLookup for ClassReads<'_, '_> {
    fn read(&mut self, index: u32) -> Result<ClassMembership, CatalogError> {
        let (configured, state) = match self.classes.entry(index) {
            Entry::Occupied(slot) => *slot.get(),
            Entry::Vacant(slot) => {
                let resolved = facility_placements::read_configuration(self.alignment, index)?;
                let configured = !resolved.links.is_empty();
                if let Some(links) = self.placement_links.as_mut().filter(|_| configured) {
                    links.insert(index, resolved.links);
                }
                *slot.insert((configured, resolved.state))
            }
        };
        Ok(ClassMembership {
            configured,
            complete: state.is_some_and(complete),
        })
    }

    fn configuration_links(&self, index: u32) -> Result<Vec<FacilityConfiguration>, CatalogError> {
        self.placement_links
            .as_ref()
            .and_then(|links| links.get(&index))
            .cloned()
            .ok_or_else(|| ExportAccountingError::ConflictingSourceDatum.into())
    }
}

pub(super) fn dependencies(
    rooms: RoomReads<'_>,
    classes: ClassReads<'_, '_>,
    mode: EvidenceMode,
) -> Vec<InteriorCoverageDependency> {
    let reported = |state| facility_placements::report_state(mode, state);
    let mut captured = BTreeMap::new();
    for (index, read) in rooms.owners {
        let vehicle_rooms = read.vehicle.and_then(reported);
        let item_rooms = read.item.and_then(reported);
        if vehicle_rooms.is_some() || item_rooms.is_some() {
            captured.insert(
                index,
                InteriorCoverageDependency {
                    record_index: index,
                    vehicle_rooms,
                    item_rooms,
                    facility_class: None,
                },
            );
        }
    }
    for (index, (_, state)) in classes.classes {
        let Some(state) = state.and_then(reported) else {
            continue;
        };
        captured
            .entry(index)
            .or_insert(InteriorCoverageDependency {
                record_index: index,
                vehicle_rooms: None,
                item_rooms: None,
                facility_class: None,
            })
            .facility_class = Some(state);
    }
    captured.into_values().collect()
}
