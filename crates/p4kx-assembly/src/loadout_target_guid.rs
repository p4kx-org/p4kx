// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fmt::{Display, Formatter, Result as FmtResult};
use std::sync::Arc;

use p4kx_dataforge::Guid;

use crate::{
    EntityNode, LoadoutClassName, LoadoutClassSelection, LoadoutReference,
    LoadoutReferenceSelection, LoadoutResolver, LoadoutXmlClassUse, Target,
};

#[derive(Debug, Clone)]
enum TargetOrigin {
    Reference(LoadoutReferenceSelection),
    ReferenceValue,
    ClassValue(Option<Box<str>>),
    Class {
        selection: LoadoutClassSelection,
        xml_use: Option<Arc<LoadoutXmlClassUse>>,
    },
}

/// A target GUID paired with its actual authored Reference or selected class-name operation.
#[derive(Debug, Clone)]
pub struct LoadoutTargetGuid {
    guid: Guid,
    origin: Option<TargetOrigin>,
}

impl LoadoutResolver<'_> {
    /// Retains immediate attachment selectors without observing their source operations.
    #[must_use]
    pub const fn retaining_root_targets(mut self) -> Self {
        self.retain_root_targets = true;
        self
    }
}

impl EntityNode {
    /// Borrows the class spelling retained by [`LoadoutResolver::retaining_root_targets`].
    #[must_use]
    pub fn retained_attachment_class(&self) -> Option<&str> {
        match self.attachment_target()?.origin.as_ref()? {
            TargetOrigin::ClassValue(spelling) => {
                Some(spelling.as_deref().unwrap_or_else(|| self.class_name()))
            }
            _ => None,
        }
    }
}

impl LoadoutTargetGuid {
    /// Reports a Reference selector retained without an observed getter.
    #[must_use]
    pub const fn retained_reference(&self) -> bool {
        matches!(self.origin, Some(TargetOrigin::ReferenceValue))
    }

    pub(crate) fn with_value(mut self, named: Target, class_name: &str) -> Self {
        if self.origin.is_none() {
            self.origin = match named {
                Target::Reference(_) => Some(TargetOrigin::ReferenceValue),
                Target::ClassName(name) => Some(TargetOrigin::ClassValue(
                    (name != class_name).then(|| name.into_boxed_str()),
                )),
                Target::Unreadable => None,
            };
        }
        self
    }

    /// Creates a GUID without an original target-selection claim.
    #[must_use]
    pub const fn unbound(guid: Guid) -> Self {
        Self { guid, origin: None }
    }

    /// Returns the exact target GUID of this selection.
    #[must_use]
    pub const fn guid(&self) -> Guid {
        self.guid
    }

    /// Borrows the authored Reference getter, when this GUID came from one.
    #[must_use]
    pub const fn selection(&self) -> Option<&LoadoutReferenceSelection> {
        match &self.origin {
            Some(TargetOrigin::Reference(selection)) => Some(selection),
            _ => None,
        }
    }

    /// Borrows the actual class getter whose selected Record supplied this GUID.
    #[must_use]
    pub const fn class_selection(&self) -> Option<&LoadoutClassSelection> {
        match &self.origin {
            Some(TargetOrigin::Class { selection, .. }) => Some(selection),
            _ => None,
        }
    }

    /// Borrows the XML occurrence that supplied this selected class, if any.
    #[must_use]
    pub fn class_xml_use(&self) -> Option<&LoadoutXmlClassUse> {
        match &self.origin {
            Some(TargetOrigin::Class { xml_use, .. }) => xml_use.as_deref(),
            _ => None,
        }
    }

    pub(crate) fn from_reference(reference: &LoadoutReference) -> Self {
        Self {
            guid: reference.guid(),
            origin: reference.selection().cloned().map(TargetOrigin::Reference),
        }
    }

    pub(crate) fn from_class(guid: Guid, class: &LoadoutClassName) -> Self {
        Self {
            guid,
            origin: class
                .selection()
                .cloned()
                .map(|selection| TargetOrigin::Class {
                    selection,
                    xml_use: None,
                }),
        }
    }

    pub(crate) fn with_xml_use(mut self, usage: Option<&LoadoutXmlClassUse>) -> Self {
        if let (Some(TargetOrigin::Class { xml_use, .. }), Some(usage)) = (&mut self.origin, usage)
        {
            *xml_use = Some(Arc::new(usage.clone()));
        }
        self
    }
}

impl PartialEq for LoadoutTargetGuid {
    fn eq(&self, other: &Self) -> bool {
        self.guid == other.guid
    }
}
impl Eq for LoadoutTargetGuid {}
impl Display for LoadoutTargetGuid {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        Display::fmt(&self.guid, formatter)
    }
}
