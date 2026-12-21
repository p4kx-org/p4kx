// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::{Model, Transform};

use crate::build::issue;
use crate::build_models::Loaded;
use crate::creature_rig;
use crate::flatten::Draft;
use crate::model_placement_sources::{BoneOwner, ModelAnchor, ModelPlacement};
use crate::placement::{self, BonePlacement, NodePlacement, PlacementSkeleton};
use crate::{
    GearPlacementSource, Issue, IssueKind, LandingGear, Part, Placement, PortDefinition, PortNode,
    PortPlacementSource, PortTransform,
};

mod docking;
mod port_pose;

pub(crate) struct PlacedPart {
    pub(crate) local: Transform,
    pub(crate) kind: Placement,
    pub(crate) port: Option<PortPlacementSource>,
    pub(crate) nodes: ModelPlacement,
    pub(crate) gear: Option<GearPlacementSource>,
}

impl PlacedPart {
    fn unanchored(kind: Placement, port: Option<PortPlacementSource>) -> Self {
        Self {
            local: Transform::IDENTITY,
            kind,
            port,
            nodes: ModelPlacement::default(),
            gear: None,
        }
    }
}

struct Anchor {
    kind: Placement,
    transform: Transform,
    source: ModelAnchor,
}

impl Anchor {
    const fn origin() -> Self {
        Self {
            kind: Placement::Origin,
            transform: Transform::IDENTITY,
            source: ModelAnchor::None,
        }
    }

    const fn node(kind: Placement, placement: NodePlacement) -> Self {
        Self {
            kind,
            transform: placement.transform,
            source: ModelAnchor::Node(placement.node),
        }
    }

    const fn bone(kind: Placement, placement: BonePlacement, owner: BoneOwner) -> Self {
        Self {
            kind,
            transform: placement.transform,
            source: ModelAnchor::Bone {
                owner,
                selection: placement.selection,
            },
        }
    }

    fn with_port_offset(
        self,
        port: &PortNode,
        definition: Option<&PortTransform>,
        model: Option<&Loaded>,
        draft: &Draft<'_>,
        issues: &mut Vec<Issue>,
    ) -> PlacedPart {
        let offset = with_offset(&self, definition, model, draft);
        issues.extend(offset.issue.map(|kind| issue(draft, kind)));
        let source =
            PortPlacementSource::anchor(port, &self.kind, definition, offset.node.is_some());
        PlacedPart {
            local: offset.transform,
            kind: self.kind,
            port: source,
            nodes: ModelPlacement::new(self.source, offset.node),
            gear: None,
        }
    }
}

/// Returns whether the parent of the part is a skin part.
pub(crate) fn under_skin(draft: &Draft<'_>, parts: &[Part]) -> bool {
    draft
        .parent
        .and_then(|parent| parts.get(parent))
        .is_some_and(|parent| parent.placement == Placement::Skin)
}

/// Returns the transform of a part to its parent's and how it was found. `rig` is the skeleton of
/// a character root that the item ports of its skins anchor to, and `prop` whether the part is a
/// prop: an Entity that is no character item and has a model without a skinned mesh, which has no
/// weights to follow the skeleton.
///
/// A part on a skin port is drawn in the bind pose of its parent, unless it is a prop. A prop
/// hangs on the bone its port names, and sits in the bind pose only where no bone is found.
pub(crate) fn place(
    draft: &Draft<'_>,
    parts: &[Part],
    model: Option<&Loaded>,
    rig: Option<PlacementSkeleton<'_>>,
    prop: bool,
    issues: &mut Vec<Issue>,
) -> PlacedPart {
    let mut unreported = Vec::new();
    let issues = if draft.hidden {
        &mut unreported
    } else {
        issues
    };
    let Some(parent) = draft.parent.and_then(|parent| parts.get(parent)) else {
        return PlacedPart::unanchored(Placement::Root, None);
    };
    if let Some(gear) = draft.gear {
        return place_gear(draft, gear, parent, issues);
    }
    let Some(port) = draft.port else {
        return PlacedPart::unanchored(Placement::Origin, None);
    };
    let is_skin = port.definition().is_some_and(PortDefinition::is_skin);
    let resolved = port.placement_helper();
    let definition = resolved.transform;
    let helper = definition
        .map(PortTransform::helper)
        .filter(|helper| !helper.is_empty());
    let on_rig = || {
        rig.zip(helper)
            .and_then(|(rig, helper)| skin_anchor(rig, parent, helper))
    };
    let anchored = if is_skin {
        match prop.then(on_rig).flatten() {
            Some(found) => found,
            None => {
                return PlacedPart::unanchored(Placement::Skin, PortPlacementSource::skin(port));
            }
        }
    } else {
        let model_anchor = anchor(parent, helper, port);
        if matches!(model_anchor.kind, Placement::Helper(_)) {
            model_anchor
        } else {
            on_rig().unwrap_or(model_anchor)
        }
    };
    let diagnostic = if is_skin {
        port.rigid_helper_diagnostic()
    } else {
        resolved.diagnostic
    };
    if let Some(diagnostic) = diagnostic {
        issues.push(issue(
            draft,
            IssueKind::PortHelperUnresolved(Box::new(diagnostic)),
        ));
    }
    if let Some(helper) = helper
        && anchored.kind == Placement::Origin
        && parent.model().is_some()
    {
        let helper = helper.to_owned();
        issues.push(issue(draft, IssueKind::HelperNotFound { helper }));
    }
    anchored.with_port_offset(port, definition, model, draft, issues)
}

fn skin_anchor(rig: PlacementSkeleton<'_>, parent: &Part, helper: &str) -> Option<Anchor> {
    let found = creature_rig::skin_port_anchor(rig, parent, helper)?;
    Some(Anchor::bone(
        Placement::Helper(helper.to_owned()),
        found,
        BoneOwner::Root,
    ))
}

struct PortOffset {
    transform: Transform,
    node: Option<usize>,
    issue: Option<IssueKind>,
}

fn with_offset(
    anchor: &Anchor,
    definition: Option<&PortTransform>,
    model: Option<&Loaded>,
    draft: &Draft<'_>,
) -> PortOffset {
    let mut offset = PortOffset {
        transform: anchor.transform,
        node: None,
        issue: None,
    };
    if let Some(definition) = definition {
        let model = model.map(|loaded| loaded.model.as_ref());
        if let Some(vehicle) = docking::vehicle_offset(draft, &anchor.kind, definition, model) {
            return vehicle;
        }
        let declared = placement::offset_transform(definition.position(), definition.rotation());
        offset.transform =
            port_pose::compose(&anchor.kind, &anchor.transform, definition, &declared);
        match placement::item_offset_placement(model, definition.offset_helper()) {
            Ok(Some(placement)) => {
                offset.transform = offset.transform.then(&placement.inverse);
                offset.node = Some(placement.node);
            }
            Ok(None) => {}
            Err(kind) => offset.issue = Some(kind),
        }
    }
    offset
}

/// Returns the transform of a landing gear: the node `bone` of its Entity's model.
fn place_gear(
    draft: &Draft<'_>,
    gear: &LandingGear,
    parent: &Part,
    issues: &mut Vec<Issue>,
) -> PlacedPart {
    let parent_model = parent.model();
    let anchor = parent_model.map_or_else(Anchor::origin, |model| {
        gear_anchor(draft, gear.bone(), model, issues)
    });
    PlacedPart {
        local: anchor.transform,
        kind: anchor.kind,
        port: None,
        nodes: ModelPlacement::new(anchor.source, None),
        gear: Some(GearPlacementSource::of(
            draft.node,
            gear,
            parent_model.is_some(),
        )),
    }
}

fn gear_anchor(
    draft: &Draft<'_>,
    bone: &str,
    parent_model: &Model,
    issues: &mut Vec<Issue>,
) -> Anchor {
    if let Some(found) = placement::node_placement(parent_model, bone) {
        return Anchor::node(Placement::Helper(bone.to_owned()), found);
    }
    let helper = bone.to_owned();
    issues.push(issue(draft, IssueKind::HelperNotFound { helper }));
    Anchor::origin()
}

/// Finds the node of the parent's model a port is anchored to: its helper as a node or as a bone
/// of the skeleton, else a node named like the port.
fn anchor(owner: &Part, helper: Option<&str>, port: &PortNode) -> Anchor {
    let Some(parent) = owner.model() else {
        return Anchor::origin();
    };
    if let Some(helper) = helper {
        if let Some(found) = placement::node_placement(parent, helper) {
            return Anchor::node(Placement::Helper(helper.to_owned()), found);
        }
        if let Some(found) = placement::bone_placement(parent, helper) {
            return Anchor::bone(
                Placement::Helper(helper.to_owned()),
                found,
                BoneOwner::Parent,
            );
        }
    }
    if let Some(alternate) =
        helper.and_then(|name| crate::javelin::copilot_hud(owner, port.name(), name))
        && let Some(found) = placement::node_placement(parent, alternate)
    {
        return Anchor::node(Placement::Helper(alternate.to_owned()), found);
    }
    placement::node_placement(parent, port.name()).map_or_else(Anchor::origin, |found| {
        Anchor::node(Placement::PortNode, found)
    })
}
