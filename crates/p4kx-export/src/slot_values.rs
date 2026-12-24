// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Projects slot values from a resolved owner without constructing field origins.

use p4kx_assembly::{Attachment, EntityNode, PortNode, Target, VehicleImplementation};
use p4kx_extraction::CancelToken;

use super::slot_owner::{Slot, SlotTypes};
use crate::CatalogError;
use crate::catalog_query_session;
use crate::loadout::ledger;

struct Port<'node> {
    parent: Option<usize>,
    node: &'node PortNode,
    min: Option<u32>,
    max: Option<u32>,
    flags: Vec<String>,
    tags: Vec<String>,
    required: Vec<String>,
    types: SlotTypes<'node>,
}

impl<'node> Port<'node> {
    fn new(
        node: &'node PortNode,
        vehicle: Option<&'node VehicleImplementation>,
        parent: Option<usize>,
    ) -> Self {
        let (min, max, flags, tags, required, types) = node.definition().map_or_else(
            || {
                vehicle.and_then(|v| v.item_port(node.name())).map_or(
                    (None, None, "", "", "", SlotTypes::Definition(&[])),
                    |xml| {
                        (
                            xml.min_size(),
                            xml.max_size(),
                            xml.flags(),
                            xml.port_tags(),
                            xml.required_tags(),
                            SlotTypes::Vehicle(xml.item_types()),
                        )
                    },
                )
            },
            |definition| {
                (
                    definition.min_size(),
                    definition.max_size(),
                    definition.flags(),
                    definition.port_tags(),
                    definition.required_tags(),
                    SlotTypes::Definition(definition.types()),
                )
            },
        );
        Self {
            parent,
            node,
            min,
            max,
            flags: ledger::flag_words(flags),
            tags: ledger::tag_words(tags),
            required: ledger::tag_words(required),
            types,
        }
    }

    fn slot(&self) -> Slot<'_> {
        let (item_guid, item_class_name, docked_vehicle) = match self.node.attachment() {
            Attachment::Entity(child) => (
                Some(child.guid()),
                Some(child.class_name()),
                child.is_docked_vehicle(),
            ),
            Attachment::Empty => (None, None, false),
            Attachment::Unresolved(target) => match target.target() {
                Target::Reference(guid) => (Some(*guid), None, false),
                Target::ClassName(name) => (None, Some(name.as_str()), false),
                Target::Unreadable => (None, None, false),
            },
        };
        Slot {
            parent: self.parent,
            name: Some(self.node.name()),
            min_size: self.min,
            max_size: self.max,
            flags: &self.flags,
            port_tags: &self.tags,
            required_tags: &self.required,
            types: self.types.clone(),
            item_guid,
            item_class_name,
            docked_vehicle,
        }
    }
}

fn append<'node>(
    ports: &'node [PortNode],
    vehicle: Option<&'node VehicleImplementation>,
    parent: Option<usize>,
    output: &mut Vec<Port<'node>>,
    cancel: Option<&CancelToken>,
) -> Result<(), CatalogError> {
    for port in ports {
        catalog_query_session::checkpoint(cancel)?;
        let index = output.len();
        output.push(Port::new(port, vehicle, parent));
        match port.attachment() {
            Attachment::Empty => append(port.nested(), None, Some(index), output, cancel)?,
            Attachment::Entity(child) if child.is_expanded() => {
                append(child.ports(), child.vehicle(), Some(index), output, cancel)?;
            }
            Attachment::Entity(_) | Attachment::Unresolved(_) => {}
        }
    }
    Ok(())
}

pub(super) fn with_slots<E: From<CatalogError>>(
    node: &EntityNode,
    cancel: Option<&CancelToken>,
    visit: impl FnOnce(&[Slot<'_>]) -> Result<(), E>,
) -> Result<(), E> {
    let mut ports = Vec::new();
    append(node.ports(), node.vehicle(), None, &mut ports, cancel)?;
    let slots: Vec<_> = ports.iter().map(Port::slot).collect();
    catalog_query_session::checkpoint(cancel)?;
    visit(&slots)
}
