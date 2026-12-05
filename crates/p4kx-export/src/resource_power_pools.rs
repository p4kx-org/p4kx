// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Borrowed power distribution declarations in their original slot order.

use p4kx_extraction::SourcedValue;

use super::ResourceNetworkLinks;
use crate::resource_number::ResourceNumber;
use crate::source_value_catalog::authored_field::{self, AuthoredMembers};
use crate::source_value_catalog::{SourceArenaOutput, SourcePayload, SourceValueRef};

pub use crate::source_value_catalog::AuthoredField as PowerPoolField;

/// Typed access to the power setup of one physical port container.
#[derive(Clone, Copy, Debug)]
pub struct PowerPoolSetup<'row, 'source>(AuthoredMembers<'row, 'source>);

impl<'source> ResourceNetworkLinks<'source> {
    /// Borrows readable power settings. The enclosing state stays on `resource_network_power_pools()`.
    #[must_use]
    pub fn power_pools(&self) -> Option<PowerPoolSetup<'_, 'source>> {
        let arena = self.resource_network_power_pools().value()?;
        Some(PowerPoolSetup(AuthoredMembers::roots(arena)))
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
        authored_field::read_node(self.arena, reference, |payload| match payload {
            SourcePayload::Struct {
                source_type,
                fields,
            } => Some(PowerPool {
                source_type,
                members: AuthoredMembers {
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
    members: AuthoredMembers<'row, 'source>,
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

    fn count(self, name: &str) -> PowerPoolField<'row, 'source, i32> {
        self.members.read(name, |payload| match payload {
            SourcePayload::Number {
                value: ResourceNumber::Int32 { value },
            } => Some(*value),
            _ => None,
        })
    }

    /// Reads the signed item count verbatim, including negative values.
    #[must_use]
    pub fn max_item_count(self) -> PowerPoolField<'row, 'source, i32> {
        self.count("maxItemCount")
    }

    /// Reads the fixed pool's declared size independently of any item count.
    #[must_use]
    pub fn pool_size(self) -> PowerPoolField<'row, 'source, i32> {
        self.count("poolSize")
    }
}
