// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Projects slot values from a resolved owner without constructing field origins.

use p4kx_assembly::{Attachment, EntityNode, PortNode, Target, VehicleImplementation};
use p4kx_extraction::CancelToken;

use super::slot_owner::{Slot, SlotTypes};
use crate::CatalogError;
use crate::catalog_query_session;
use crate::loadout::ledger;

/// Issues reported while resolving a slot owner, without a completeness assessment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct SlotReadIssues {
    /// Ports whose authored attachment could not be resolved.
    pub unresolved_attachments: usize,
    /// Blocking issues on visited entities, including vehicle implementation issues.
    pub loadout_issues: usize,
    /// Issues from loaded vehicle implementations, also counted in `loadout_issues`.
    pub vehicle_issues: usize,
}

impl SlotReadIssues {
    /// Returns whether any visited port or entity reported a problem.
    /// A negative result cannot establish that all dependencies were read.
    #[must_use]
    pub const fn any(&self) -> bool {
        self.unresolved_attachments != 0 || self.loadout_issues != 0 || self.vehicle_issues != 0
    }

    fn observe(&mut self, node: &EntityNode) {
        self.loadout_issues += node.issues().len();
        if let Some(vehicle) = node.vehicle() {
            self.vehicle_issues += vehicle.issues().len();
        }
    }
}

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
    issues: &mut SlotReadIssues,
    cancel: Option<&CancelToken>,
) -> Result<(), CatalogError> {
    for port in ports {
        catalog_query_session::checkpoint(cancel)?;
        let index = output.len();
        output.push(Port::new(port, vehicle, parent));
        match port.attachment() {
            Attachment::Empty => append(port.nested(), None, Some(index), output, issues, cancel)?,
            Attachment::Entity(child) => {
                issues.observe(child);
                if !child.is_expanded() {
                    continue;
                }
                append(
                    child.ports(),
                    child.vehicle(),
                    Some(index),
                    output,
                    issues,
                    cancel,
                )?;
            }
            Attachment::Unresolved(_) => issues.unresolved_attachments += 1,
        }
    }
    Ok(())
}

pub(super) fn with_slots<E: From<CatalogError>>(
    node: &EntityNode,
    cancel: Option<&CancelToken>,
    visit: impl FnOnce(&[Slot<'_>], SlotReadIssues) -> Result<(), E>,
) -> Result<(), E> {
    let mut ports = Vec::new();
    let mut issues = SlotReadIssues::default();
    issues.observe(node);
    append(
        node.ports(),
        node.vehicle(),
        None,
        &mut ports,
        &mut issues,
        cancel,
    )?;
    let slots: Vec<_> = ports.iter().map(Port::slot).collect();
    catalog_query_session::checkpoint(cancel)?;
    visit(&slots, issues)
}
