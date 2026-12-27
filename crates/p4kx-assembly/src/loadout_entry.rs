// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_dataforge::Guid;

use crate::{Attachment, EntityNode, PortNode, Target};

/// One port of the default Loadout that holds something, at its path of port names.
#[derive(Debug, Clone)]
pub struct LoadoutEntry<'n> {
    pub(crate) path: String,
    pub(crate) port: &'n PortNode,
    leaf_cycle_ancestor: Option<&'n EntityNode>,
    pub(crate) port_ordinals: Option<Box<[usize]>>,
}

impl<'n> LoadoutEntry<'n> {
    pub(crate) fn collect(root: &'n EntityNode, positions: bool) -> Vec<Self> {
        use std::convert::Infallible;
        let mut entries = Vec::new();
        match root.try_visit_indexed_ports(|path, route, ordinals| {
            if let Some((&port, parents)) = route.split_last()
                && !matches!(port.attachment, Attachment::Empty)
            {
                entries.push(Self {
                    path: path.to_owned(),
                    port,
                    leaf_cycle_ancestor: repeated_ancestor(root, parents, port),
                    port_ordinals: positions.then(|| ordinals.into()),
                });
            }
            Ok::<_, Infallible>(())
        }) {
            Ok(()) => entries,
            Err(never) => match never {},
        }
    }

    /// Returns the path of port names joined by `/`.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Borrows the repeated physical ancestor when a cycle has no nested Loadout entries.
    #[must_use]
    pub const fn leaf_cycle_ancestor(&self) -> Option<&'n EntityNode> {
        self.leaf_cycle_ancestor
    }

    /// Borrows the physical route through sibling port arrays when requested.
    #[must_use]
    pub fn port_ordinals(&self) -> Option<&[usize]> {
        self.port_ordinals.as_deref()
    }

    /// Returns the port.
    #[must_use]
    pub const fn port(&self) -> &'n PortNode {
        self.port
    }

    /// Returns the Entity attached to the port, or `None` when the attachment cannot be resolved.
    #[must_use]
    pub fn entity(&self) -> Option<&'n EntityNode> {
        match &self.port.attachment {
            Attachment::Entity(node) => Some(node.as_ref()),
            _ => None,
        }
    }

    /// Returns the class name of the attached Entity, or the class name the Loadout names when
    /// the attachment cannot be resolved by it.
    #[must_use]
    pub fn class_name(&self) -> Option<&'n str> {
        match &self.port.attachment {
            Attachment::Entity(node) => Some(node.class_name()),
            Attachment::Unresolved(unresolved) => match &unresolved.target {
                Target::ClassName(name) => Some(name),
                _ => None,
            },
            Attachment::Empty => None,
        }
    }

    /// Returns the GUID of the attached Entity's Record, or of the Record the Loadout names when
    /// the attachment cannot be resolved.
    #[must_use]
    pub const fn guid(&self) -> Option<Guid> {
        match &self.port.attachment {
            Attachment::Entity(node) => Some(node.guid),
            Attachment::Unresolved(unresolved) => match &unresolved.target {
                Target::Reference(guid) => Some(*guid),
                _ => None,
            },
            Attachment::Empty => None,
        }
    }
}

fn repeated_ancestor<'n>(
    root: &'n EntityNode,
    parents: &[&'n PortNode],
    port: &PortNode,
) -> Option<&'n EntityNode> {
    let Attachment::Unresolved(missing) = port.attachment() else {
        return None;
    };
    let index = missing.leaf_cycle_record?;
    // The cycle guard compares GUIDs, which can alias distinct physical Records.
    for parent in parents.iter().rev() {
        if let Attachment::Entity(node) = parent.attachment()
            && node.record_index() == Some(index)
        {
            return Some(node);
        }
    }
    (root.record_index() == Some(index)).then_some(root)
}
