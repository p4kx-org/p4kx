// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Borrowed links between a carryable component and its authored equip state and actions.

use super::{InteractionConfiguration, InteractionFields};
use crate::source_value_catalog::authored_field::AuthoredMembers;
use crate::source_value_catalog::{AuthoredField, SourcePayload, SourceWeakReference};

/// The three optional equip links on one carryable component.
#[derive(Clone, Copy, Debug)]
pub struct CarryableEquip<'row, 'source>(AuthoredMembers<'row, 'source>);

/// The authored carryable state container, independent of the action links.
#[derive(Clone, Copy, Debug)]
pub struct CarryableStates<'row, 'source>(AuthoredMembers<'row, 'source>);

impl<'source> InteractionConfiguration<'source> {
    /// Borrows the equip declarations only on carryable components, even when grip data is absent.
    #[must_use]
    pub fn carryable_equip(&self) -> Option<CarryableEquip<'_, 'source>> {
        if !matches!(self.fields, InteractionFields::Carryable { .. }) {
            return None;
        }
        Some(CarryableEquip(AuthoredMembers::roots(
            self.source().additional_fields(),
        )))
    }
}

impl<'row, 'source> CarryableEquip<'row, 'source> {
    /// Reads the enclosing state declaration without collapsing a missing or unreadable parent.
    #[must_use]
    pub fn states(self) -> AuthoredField<'row, 'source, CarryableStates<'row, 'source>> {
        self.0
            .read("carryableStatesParams", |payload| match payload {
                SourcePayload::Struct { fields, .. } => Some(CarryableStates(AuthoredMembers {
                    arena: self.0.arena,
                    fields,
                })),
                _ => None,
            })
    }

    /// Reads the original link to the item port interaction.
    #[must_use]
    pub fn equip_to_item_port_interaction(
        self,
    ) -> AuthoredField<'row, 'source, &'row SourceWeakReference<'source>> {
        link(self.0, "equipToItemportInteraction")
    }

    /// Reads the independent off-hand interaction link.
    #[must_use]
    pub fn off_hand_equip_to_item_port_interaction(
        self,
    ) -> AuthoredField<'row, 'source, &'row SourceWeakReference<'source>> {
        link(self.0, "offHandEquipToItemportInteraction")
    }
}

impl<'row, 'source> CarryableStates<'row, 'source> {
    /// Reads the original link to the equipped suit state.
    #[must_use]
    pub fn equipped_to_suit_state(
        self,
    ) -> AuthoredField<'row, 'source, &'row SourceWeakReference<'source>> {
        link(self.0, "equippedToSuitState")
    }
}

fn link<'row, 'source>(
    members: AuthoredMembers<'row, 'source>,
    name: &str,
) -> AuthoredField<'row, 'source, &'row SourceWeakReference<'source>> {
    members.read(name, |payload| match payload {
        SourcePayload::WeakReference { value } => Some(value.as_ref()),
        _ => None,
    })
}
