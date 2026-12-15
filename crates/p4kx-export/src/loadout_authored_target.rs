// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Original loadout selectors and ambiguous target evidence.

use super::LoadoutPort;

/// The authored selector, retaining class spelling only when the Record differs.
#[derive(Debug)]
pub(crate) enum AuthoredTarget {
    Class {
        spelling: Option<Box<str>>,
        ambiguous: bool,
    },
    Reference {
        ambiguous: bool,
    },
}

impl LoadoutPort {
    /// Borrows the class spelling selected by the Loadout getter.
    pub(crate) fn authored_item_class(&self) -> Option<&str> {
        let AuthoredTarget::Class { spelling, .. } = self.authored_target.as_ref()? else {
            return None;
        };
        spelling.as_deref().or_else(|| self.item_class_name())
    }

    /// Returns only GUIDs authored as References.
    pub(crate) fn authored_item_reference(&self) -> Option<p4kx_extraction::Guid> {
        let AuthoredTarget::Reference { .. } = self.authored_target.as_ref()? else {
            return None;
        };
        self.item_guid()
    }

    /// Reports whether multiple Records match this port's own selector.
    pub(crate) const fn ambiguous_item_target(&self) -> bool {
        match self.authored_target {
            Some(
                AuthoredTarget::Class { ambiguous, .. } | AuthoredTarget::Reference { ambiguous },
            ) => ambiguous,
            None => false,
        }
    }
}
