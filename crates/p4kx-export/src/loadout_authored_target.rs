// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Original loadout selectors and ambiguous target evidence.

use p4kx_assembly::{Attachment, LoadoutError, Target};
use p4kx_extraction::DataForge;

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

impl AuthoredTarget {
    pub(crate) fn read(
        attachment: &Attachment,
        forge: Option<&DataForge<'_>>,
        spelling: Option<Box<str>>,
    ) -> Option<Self> {
        let reference = |guid| Self::Reference {
            ambiguous: forge.is_some_and(|forge| forge.records_by_guid(guid).nth(1).is_some()),
        };
        match attachment {
            Attachment::Empty => None,
            Attachment::Unresolved(unresolved) => match unresolved.target() {
                Target::Reference(guid) => Some(reference(*guid)),
                Target::ClassName(_) => Some(Self::Class {
                    spelling: None,
                    ambiguous: matches!(unresolved.error(), LoadoutError::AmbiguousClass { .. }),
                }),
                Target::Unreadable => None,
            },
            Attachment::Entity(child) => {
                let target = child.attachment_target()?;
                if target.class_selection().is_some() || child.retained_attachment_class().is_some()
                {
                    Some(Self::Class {
                        spelling,
                        ambiguous: child
                            .issues()
                            .iter()
                            .any(|issue| matches!(issue, LoadoutError::AmbiguousClass { .. })),
                    })
                } else {
                    (target.selection().is_some() || target.retained_reference())
                        .then(|| reference(target.guid()))
                }
            }
        }
    }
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
