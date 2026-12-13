// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use super::aggregate_evidence::{VehicleAggregateEvidence, VehicleEvidenceCapture};
use super::read;
use crate::markup::Element;
use crate::{VehicleAttributeEvidence, VehicleImplementation, VehiclePart, VehicleXmlSite};

/// The array that receives a measured original damage threshold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum VehicleThresholdKind {
    /// Damage at which the part destroys the vehicle.
    Destruction,
    /// Damage at which the part detaches.
    Detach,
}

/// Original fields of a threshold admitted by the vehicle totals traversal.
#[derive(Debug, Clone, Copy)]
pub struct VehicleThresholdUse<'vehicle> {
    kind: VehicleThresholdKind,
    index: usize,
    part: &'vehicle VehiclePart,
    behavior: Option<&'vehicle BehaviorEvidence>,
}

impl<'vehicle> VehicleThresholdUse<'vehicle> {
    pub(super) const fn new(
        kind: VehicleThresholdKind,
        index: usize,
        part: &'vehicle VehiclePart,
        behavior: Option<&'vehicle BehaviorEvidence>,
    ) -> Self {
        Self {
            kind,
            index,
            part,
            behavior,
        }
    }

    /// Returns which threshold array received the original part.
    #[must_use]
    pub const fn kind(self) -> VehicleThresholdKind {
        self.kind
    }

    /// Returns the output ordinal in that array.
    #[must_use]
    pub const fn index(self) -> usize {
        self.index
    }

    /// Borrows the original field and assignment selectors of the effective part.
    #[must_use]
    pub fn attribute(self, name: &str) -> Option<&'vehicle VehicleAttributeEvidence> {
        self.part.origins.evidence(name).map(Arc::as_ref)
    }

    /// Borrows the first matching Destroy behavior's numeric input when it supplied one.
    #[must_use]
    pub fn destruction_ratio(self) -> Option<&'vehicle VehicleAttributeEvidence> {
        self.behavior.and_then(|behavior| behavior.ratio.as_deref())
    }

    /// Visits the observed original search for the first matching Destroy behavior.
    pub fn behavior_selectors(self) -> impl Iterator<Item = &'vehicle VehicleXmlSite> {
        self.behavior
            .into_iter()
            .flat_map(|behavior| behavior.selection.selectors())
    }

    /// Reports whether the original behavior lookup retained its consulted coordinates.
    #[must_use]
    pub fn behavior_selectors_complete(self) -> bool {
        self.behavior
            .is_some_and(|behavior| behavior.selection.has_complete_coordinates())
    }
}

#[derive(Debug, Clone)]
pub(super) struct BehaviorEvidence {
    selection: VehicleAggregateEvidence,
    ratio: Option<Arc<VehicleAttributeEvidence>>,
}

impl VehicleImplementation {
    /// Borrows original document decisions used before interpreting the effective parts.
    pub fn threshold_document_selectors(&self) -> impl Iterator<Item = &VehicleXmlSite> {
        self.declarations
            .aggregate
            .as_ref()
            .zip(self.declarations.rolling_documents)
            .into_iter()
            .flat_map(|(evidence, checkpoint)| evidence.prefix_selectors(checkpoint))
    }

    /// Reports whether the original document decisions retain their complete evidence.
    #[must_use]
    pub fn threshold_document_selectors_complete(&self) -> bool {
        self.declarations
            .aggregate
            .as_ref()
            .zip(self.declarations.rolling_documents)
            .is_some_and(|(evidence, checkpoint)| evidence.prefix_complete(checkpoint))
    }
}

pub(super) fn destruction(
    part: &Element,
    path: Option<&[Option<VehicleXmlSite>]>,
) -> (Option<f64>, Option<BehaviorEvidence>) {
    let mut trace = path.map(|path| {
        let mut capture = VehicleEvidenceCapture::new();
        for site in path {
            capture.selection(site.clone());
        }
        capture
    });
    element(&mut trace, part, "$children");
    let winner = part.children.iter().find_map(|child| {
        element(&mut trace, child, "$name");
        if child.name.eq_ignore_ascii_case("DamageBehaviors") {
            winner(child, &mut trace)
        } else {
            None
        }
    });
    let ratio = winner.and_then(|behavior| read::number(behavior.attribute("damageRatioMin")));
    let origin = trace.map(|mut trace| {
        let authored = winner.and_then(|behavior| {
            if ratio.is_none() {
                if behavior.attribute("damageRatioMin").is_some()
                    && behavior.origins.evidence("damageRatioMin").is_none()
                {
                    trace.issue(super::VehicleAggregateIssue::OriginalEvidenceUnavailable);
                }
                trace.field(behavior, "damageRatioMin");
                None
            } else {
                let origin = behavior.origins.evidence("damageRatioMin").cloned();
                if origin.is_none() {
                    trace.issue(super::VehicleAggregateIssue::OriginalEvidenceUnavailable);
                }
                origin
            }
        });
        BehaviorEvidence {
            selection: trace.finish(),
            ratio: authored,
        }
    });
    (winner.map(|_| ratio.unwrap_or(1.0)), origin)
}

fn winner<'part>(
    children: &'part Element,
    trace: &mut Option<VehicleEvidenceCapture>,
) -> Option<&'part Element> {
    element(trace, children, "$children");
    children.children.iter().find(|behavior| {
        element(trace, behavior, "$children");
        let group = behavior.children.iter().find(|group| {
            element(trace, group, "$name");
            group.name.eq_ignore_ascii_case("Group")
        });
        if let (Some(trace), Some(group)) = (trace.as_mut(), group) {
            trace.field(group, "name");
        }
        group
            .and_then(|group| group.attribute("name"))
            .is_some_and(|name| name.eq_ignore_ascii_case("Destroy"))
    })
}

fn element(trace: &mut Option<VehicleEvidenceCapture>, value: &Element, field: &str) {
    if let Some(trace) = trace {
        trace.element(value, field);
    }
}
