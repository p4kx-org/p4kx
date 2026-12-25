// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Borrowed slot trees for selected physical Ship and Item owners.

use std::num::NonZeroUsize;

use p4kx_extraction::{CancelToken, Guid};

use super::ParsedCatalogQueries;
use super::equipment::{
    LoadoutOwnerKind, LoadoutOwnerSelection, LoadoutPort, LoadoutVisitSummary, PortType,
};
use crate::CatalogError;
use crate::catalog_query_session;

/// One selected physical Record and its resolved slots in parent-first depth-first order.
#[derive(Debug)]
#[non_exhaustive]
pub struct SlotOwner<'owner> {
    /// Physical DataForge Record position, distinct even for equal GUIDs.
    pub record_index: u32,
    /// Original Ship or Item GUID.
    pub entity_guid: Guid,
    /// Category of the selected Record.
    pub entity_kind: LoadoutOwnerKind,
    /// Whether all required resolver and alignment dependencies for this owner are complete.
    pub dependencies_complete: bool,
    /// No row yields `None`. A resolved row with no ports yields an empty slice.
    pub slots: Option<&'owner [Slot<'owner>]>,
}

/// One slot occurrence and its factory attachment.
#[derive(Debug)]
#[non_exhaustive]
pub struct Slot<'owner> {
    /// Zero-based index of the enclosing slot in this owner, or `None` at the root.
    pub parent: Option<usize>,
    /// Original port name when available.
    pub name: Option<&'owner str>,
    /// Smallest permitted item size.
    pub min_size: Option<u32>,
    /// Largest permitted item size.
    pub max_size: Option<u32>,
    /// Normalized flag words in source order.
    pub flags: &'owner [String],
    /// Tags offered by the port.
    pub port_tags: &'owner [String],
    /// Tags required of the attachment.
    pub required_tags: &'owner [String],
    /// Resolved or authored GUID of the attached item or docked vehicle.
    pub item_guid: Option<Guid>,
    /// Resolved or authored class name of the attachment.
    pub item_class_name: Option<&'owner str>,
    /// Whether the attached entity is a docked vehicle.
    pub docked_vehicle: bool,
    pub(super) types: SlotTypes<'owner>,
}

/// One accepted item type and its declared subtypes.
#[derive(Debug)]
#[non_exhaustive]
pub struct SlotType<'owner> {
    /// Type name when declared.
    pub item_type: Option<&'owner str>,
    /// Permitted subtypes in source order, empty when unspecified or unrestricted.
    pub sub_types: &'owner [String],
}

#[derive(Clone)]
pub(super) enum SlotTypes<'owner> {
    Catalog(&'owner [PortType]),
    Definition(&'owner [p4kx_assembly::PortType]),
    Vehicle(&'owner [p4kx_assembly::VehicleItemType]),
}

impl std::fmt::Debug for SlotTypes<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Catalog(types) => types.fmt(f),
            Self::Definition(types) => types.fmt(f),
            Self::Vehicle(types) => types.fmt(f),
        }
    }
}

impl<'owner> Iterator for SlotTypes<'owner> {
    type Item = SlotType<'owner>;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Catalog(types) => {
                let kind = types.split_off_first()?;
                Some(SlotType {
                    item_type: kind.source_item_type().value().map(String::as_str),
                    sub_types: kind.sub_types(),
                })
            }
            Self::Definition(types) => {
                let kind = types.split_off_first()?;
                Some(SlotType {
                    item_type: kind.declared_name(),
                    sub_types: kind.sub_types(),
                })
            }
            Self::Vehicle(types) => {
                let kind = types.split_off_first()?;
                Some(SlotType {
                    item_type: Some(kind.item_type()),
                    sub_types: kind.subtypes(),
                })
            }
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = match self {
            Self::Catalog(types) => types.len(),
            Self::Definition(types) => types.len(),
            Self::Vehicle(types) => types.len(),
        };
        (n, Some(n))
    }
}

impl ExactSizeIterator for SlotTypes<'_> {}

impl<'owner> Slot<'owner> {
    /// Iterates accepted type declarations in source order.
    pub fn types(&self) -> impl ExactSizeIterator<Item = SlotType<'owner>> {
        self.types.clone()
    }

    fn count(ports: &[LoadoutPort], cancel: Option<&CancelToken>) -> Result<usize, CatalogError> {
        let mut count = ports.len();
        for port in ports {
            catalog_query_session::checkpoint(cancel)?;
            let children = port.ports();
            if !children.is_empty() {
                count += Self::count(children, cancel)?;
            }
        }
        Ok(count)
    }

    fn append(
        slots: &mut Vec<Self>,
        ports: &'owner [LoadoutPort],
        parent: Option<usize>,
        cancel: Option<&CancelToken>,
    ) -> Result<(), CatalogError> {
        for port in ports {
            catalog_query_session::checkpoint(cancel)?;
            let index = slots.len();
            slots.push(Self {
                parent,
                name: port.name().value().map(String::as_str),
                min_size: port.min_size(),
                max_size: port.max_size(),
                flags: port.flags(),
                port_tags: port.port_tags(),
                required_tags: port.required_tags(),
                item_guid: port.item_guid(),
                item_class_name: port.item_class_name(),
                docked_vehicle: port.docked_vehicle(),
                types: SlotTypes::Catalog(port.types()),
            });
            let children = port.ports();
            if !children.is_empty() {
                Self::append(slots, children, Some(index), cancel)?;
            }
        }
        Ok(())
    }
}

impl ParsedCatalogQueries<'_> {
    /// Visits selected slot trees on the caller in canonical owner order.
    ///
    /// Selection, read-ahead and coverage follow [`Self::visit_loadout_owners_parallel`].
    /// Each callback borrows only the current owner's slot data.
    ///
    /// # Errors
    /// Returns input, Archive-change, cancellation or visitor errors.
    pub fn visit_slot_owners_parallel<E: From<CatalogError>>(
        &self,
        selection: LoadoutOwnerSelection<'_>,
        window: NonZeroUsize,
        cancel: Option<&CancelToken>,
        mut visit: impl FnMut(&SlotOwner<'_>) -> Result<(), E>,
    ) -> Result<LoadoutVisitSummary, E> {
        self.visit_loadout_owners_parallel(selection, window, cancel, |owner| {
            let slots = if let Some(row) = &owner.row {
                let mut slots = Vec::with_capacity(Slot::count(row.ports(), cancel)?);
                Slot::append(&mut slots, row.ports(), None, cancel)?;
                Some(slots)
            } else {
                None
            };
            visit(&SlotOwner {
                record_index: owner.record_index,
                entity_guid: owner.entity_guid,
                entity_kind: owner.entity_kind,
                dependencies_complete: owner.dependencies.is_complete(),
                slots: slots.as_deref(),
            })
        })
    }
}

#[cfg(test)]
#[path = "slot_owner_tests.rs"]
mod tests;
