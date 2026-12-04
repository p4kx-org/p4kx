// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Borrowed power distribution declarations in their original slot order.

use p4kx_extraction::SourcedValue;

use super::ResourceNetworkLinks;
use crate::resource_number::ResourceNumber;
use crate::source_value_catalog::{
    SourceArenaOutput, SourceField, SourceNode, SourcePayload, SourceValueRef,
};

/// A typed reading of one original field or array occurrence.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum PowerPoolField<'row, 'source, T> {
    /// No declaration or no slot at this ordinal.
    Missing,
    /// More than one field carries the requested name.
    Ambiguous,
    /// The occurrence does not resolve in this owner's arena.
    MissingNode,
    /// The original state and optional decoder error explain the missing value.
    Unavailable(&'row SourceNode<'source>),
    /// The original value has a different representation.
    Unexpected(&'row SourceNode<'source>),
    /// The typed value and its original evidence.
    Present {
        /// The exact occurrence in the declaration.
        node: &'row SourceNode<'source>,
        /// The decoded value without inference.
        value: T,
    },
}

impl<'row, 'source, T> PowerPoolField<'row, 'source, T> {
    /// Borrows the original state, marker and evidence when a unique node exists.
    #[must_use]
    pub const fn node(&self) -> Option<&'row SourceNode<'source>> {
        match self {
            Self::Present { node, .. } | Self::Unavailable(node) | Self::Unexpected(node) => {
                Some(*node)
            }
            Self::Missing | Self::Ambiguous | Self::MissingNode => None,
        }
    }

    /// Returns the typed value when present.
    #[must_use]
    pub fn into_value(self) -> Option<T> {
        match self {
            Self::Present { value, .. } => Some(value),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Members<'row, 'source> {
    arena: &'row SourceArenaOutput<'source>,
    fields: &'row [SourceField<'source>],
}

impl<'row, 'source> Members<'row, 'source> {
    fn read<T>(
        self,
        name: &str,
        decode: impl FnOnce(&'row SourcePayload<'source>) -> Option<T>,
    ) -> PowerPoolField<'row, 'source, T> {
        let mut matching = self
            .fields
            .iter()
            .filter(|field| field.name().value().copied() == Some(name));
        let Some(field) = matching.next() else {
            return PowerPoolField::Missing;
        };
        if matching.next().is_some() {
            return PowerPoolField::Ambiguous;
        }
        read_node(self.arena, field.value(), decode)
    }

    fn count(self, name: &str) -> PowerPoolField<'row, 'source, i32> {
        self.read(name, |payload| match payload {
            SourcePayload::Number {
                value: ResourceNumber::Int32 { value },
            } => Some(*value),
            _ => None,
        })
    }
}

fn read_node<'row, 'source, T>(
    arena: &'row SourceArenaOutput<'source>,
    reference: SourceValueRef,
    decode: impl FnOnce(&'row SourcePayload<'source>) -> Option<T>,
) -> PowerPoolField<'row, 'source, T> {
    let Some(node) = arena.value(reference) else {
        return PowerPoolField::MissingNode;
    };
    let Some(payload) = node.value().value() else {
        return PowerPoolField::Unavailable(node);
    };
    decode(payload).map_or(PowerPoolField::Unexpected(node), |value| {
        PowerPoolField::Present { node, value }
    })
}

/// Typed access to the power setup of one physical port container.
#[derive(Clone, Copy, Debug)]
pub struct PowerPoolSetup<'row, 'source>(Members<'row, 'source>);

impl<'source> ResourceNetworkLinks<'source> {
    /// Borrows readable power settings. The enclosing state stays on `resource_network_power_pools()`.
    #[must_use]
    pub fn power_pools(&self) -> Option<PowerPoolSetup<'_, 'source>> {
        let arena = self.resource_network_power_pools().value()?;
        Some(PowerPoolSetup(Members {
            arena,
            fields: arena.roots(),
        }))
    }
}

impl<'row, 'source> PowerPoolSetup<'row, 'source> {
    /// Reads the authored default distribution switch.
    #[must_use]
    pub fn max_default_distribution(self) -> PowerPoolField<'row, 'source, bool> {
        self.0
            .read("maxDefaultDistribution", |payload| match payload {
                SourcePayload::Boolean { value } => Some(*value),
                _ => None,
            })
    }

    /// Reads the original array, retaining empty arrays and every null slot.
    #[must_use]
    pub fn item_pools(self) -> PowerPoolField<'row, 'source, PowerPoolSlots<'row, 'source>> {
        self.0.read("itemPools", |payload| match payload {
            SourcePayload::Array { elements } => Some(PowerPoolSlots {
                arena: self.0.arena,
                elements,
            }),
            _ => None,
        })
    }
}

/// One occurrence in a power pool array, including its source state.
pub type PowerPoolSlot<'row, 'source> = PowerPoolField<'row, 'source, PowerPool<'row, 'source>>;

/// Borrowed ordered slots for one setup.
#[derive(Clone, Copy, Debug)]
pub struct PowerPoolSlots<'row, 'source> {
    arena: &'row SourceArenaOutput<'source>,
    elements: &'row [SourceValueRef],
}

impl<'row, 'source> PowerPoolSlots<'row, 'source> {
    /// Reads one original zero-based slot without skipping null or unreadable entries.
    #[must_use]
    pub fn get(self, ordinal: usize) -> PowerPoolSlot<'row, 'source> {
        let Some(&reference) = self.elements.get(ordinal) else {
            return PowerPoolField::Missing;
        };
        self.read(reference)
    }

    /// Visits all slots in source order with their zero-based ordinals.
    pub fn slots(self) -> impl ExactSizeIterator<Item = (usize, PowerPoolSlot<'row, 'source>)> {
        self.elements
            .iter()
            .copied()
            .map(move |reference| self.read(reference))
            .enumerate()
    }

    fn read(self, reference: SourceValueRef) -> PowerPoolSlot<'row, 'source> {
        read_node(self.arena, reference, |payload| match payload {
            SourcePayload::Struct {
                source_type,
                fields,
            } => Some(PowerPool {
                source_type,
                members: Members {
                    arena: self.arena,
                    fields,
                },
            }),
            _ => None,
        })
    }
}

/// A concrete pool with its original type and independent declarations.
#[derive(Clone, Copy, Debug)]
pub struct PowerPool<'row, 'source> {
    source_type: &'row SourcedValue<&'source str>,
    members: Members<'row, 'source>,
}

impl<'row, 'source> PowerPool<'row, 'source> {
    /// Borrows the concrete class, including unrecognized variants.
    #[must_use]
    pub const fn source_type(self) -> &'row SourcedValue<&'source str> {
        self.source_type
    }

    /// Reads the authored item type option.
    #[must_use]
    pub fn item_type(self) -> PowerPoolField<'row, 'source, &'source str> {
        self.members.read("itemType", |payload| match payload {
            SourcePayload::Enum { value } => Some(*value),
            _ => None,
        })
    }

    /// Reads the signed item count verbatim, including negative values.
    #[must_use]
    pub fn max_item_count(self) -> PowerPoolField<'row, 'source, i32> {
        self.members.count("maxItemCount")
    }

    /// Reads the fixed pool's declared size independently of any item count.
    #[must_use]
    pub fn pool_size(self) -> PowerPoolField<'row, 'source, i32> {
        self.members.count("poolSize")
    }
}
