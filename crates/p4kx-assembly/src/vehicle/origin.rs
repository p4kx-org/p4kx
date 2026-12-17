// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::EntryOrigin;

use super::aggregate_evidence::Checkpoint;
use super::{VehicleAggregateEvidence, VehicleImplementation};
use crate::{LoadoutFileObservation, VehicleAttributeEvidence, VehicleXmlSite};

/// Where the value of a part's attribute comes from once the Modification is applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ValueOrigin {
    /// The implementation file named by the Entity.
    #[default]
    Base,
    /// The patch file of the Modification, which replaced or merged the part.
    Patch,
    /// An `Elem` of the Modification, which set the attribute.
    Elem,
}

impl ValueOrigin {
    /// Returns the stable code of the origin, e.g. `elem`.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Patch => "patch",
            Self::Elem => "elem",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct DeclarationOrigins {
    pub(super) item_port_tags: Option<Arc<VehicleAttributeEvidence>>,
    pub(super) required_item_tags: Option<Arc<VehicleAttributeEvidence>>,
    pub(super) aggregate: Option<VehicleAggregateEvidence>,
    pub(super) totals_observed: bool,
    pub(super) threshold_behaviors: Vec<Option<super::threshold::BehaviorEvidence>>,
    pub(super) port_documents: Option<Checkpoint>,
    pub(super) port_parts: Option<VehicleAggregateEvidence>,
    pub(super) port_occurrences: Vec<Checkpoint>,
    pub(super) rolling_documents: Option<Checkpoint>,
    pub(super) rolling_parts: Option<VehicleAggregateEvidence>,
    pub(super) running_gear: Option<Box<super::running_gear_evidence::Evidence>>,
    pub(super) base: Option<EntryOrigin>,
    pub(super) patch: Option<EntryOrigin>,
    pub(super) patch_route: Option<PatchRoute>,
    pub(super) structure_base: Option<LoadoutFileObservation>,
    pub(super) structure_patch: Option<LoadoutFileObservation>,
}

#[derive(Debug, Clone)]
pub(super) struct PatchRoute {
    pub(super) file: LoadoutFileObservation,
    pub(super) selector: VehicleXmlSite,
}

impl PartialEq for DeclarationOrigins {
    fn eq(&self, other: &Self) -> bool {
        let binding = |origin: &Option<EntryOrigin>| origin.as_ref().map(EntryOrigin::binding);
        binding(&self.base) == binding(&other.base) && binding(&self.patch) == binding(&other.patch)
    }
}

impl VehicleImplementation {
    /// Borrows the effective vehicle-wide item port tags and their attribute evidence.
    #[must_use]
    pub fn item_port_tags_source(&self) -> (Option<&str>, Option<&VehicleAttributeEvidence>) {
        (
            self.item_port_tags.as_deref(),
            self.declarations.item_port_tags.as_deref(),
        )
    }

    /// Borrows the effective tags required of items and their attribute evidence.
    #[must_use]
    pub fn required_item_tags_source(&self) -> (Option<&str>, Option<&VehicleAttributeEvidence>) {
        (
            self.required_item_tags.as_deref(),
            self.declarations.required_item_tags.as_deref(),
        )
    }

    /// Borrows the successfully applied explicit patch operation and its original path attribute.
    #[must_use]
    pub fn explicit_patch_source(&self) -> Option<(&LoadoutFileObservation, &VehicleXmlSite)> {
        let route = self.declarations.patch_route.as_ref()?;
        Some((&route.file, &route.selector))
    }

    pub(crate) fn explicit_patch_selector(
        &self,
        evidence: &VehicleAttributeEvidence,
    ) -> Option<&VehicleXmlSite> {
        let (file, selector) = self.explicit_patch_source()?;
        std::iter::once(evidence.original())
            .chain(evidence.selectors())
            .any(|site| site.file().is_same_operation(file))
            .then_some(selector)
    }

    /// Returns the original archive input supplying the effective declaration.
    #[must_use]
    pub const fn declaration_origin(&self, origin: ValueOrigin) -> Option<&EntryOrigin> {
        match origin {
            ValueOrigin::Base | ValueOrigin::Elem => self.declarations.base.as_ref(),
            ValueOrigin::Patch => self.declarations.patch.as_ref(),
        }
    }

    /// Returns the path of the file a value with `origin` was read from: the implementation file
    /// for [`ValueOrigin::Base`] and [`ValueOrigin::Elem`], whose `Elem` it holds, and the patch
    /// file for [`ValueOrigin::Patch`]. `None` when the origin is `Patch` and no patch file was
    /// applied.
    #[must_use]
    pub fn source_path(&self, origin: ValueOrigin) -> Option<&str> {
        match origin {
            ValueOrigin::Patch => self.patch_path(),
            ValueOrigin::Base | ValueOrigin::Elem => Some(self.path()),
        }
    }
}
