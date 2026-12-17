// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Matches complete groups of landing covers, engine mounts and wing shells.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::arms::Arms;
use super::canopy::Canopy;
use super::cladding::Cladding;
use super::covers::Covers;
use super::deck::{self, Deck};
use super::delta::Delta;
use super::dorsal::Dorsal;
use super::fan::Fairing;
use super::foredeck::Foredeck;
use super::freelancer::{self, Freelancer};
use super::nose::Nose;
use super::panels::{self, Panels};
use super::rails::Rails;
use super::recess::Recess;
use super::shoulder::Shoulder;
use super::side_pods::SidePods;
use super::spoiler::Spoiler;
use super::stern::Stern;
use super::upper_flaps::UpperFlaps;
use super::{hierarchy, hole, lining, pair, split_panel, steps, windscreen};

fn covers(model: &Model, coarse: &Lod) -> Option<BTreeSet<usize>> {
    let shin = hierarchy::unique(model, "anim_foot_shin002")?;
    let upper = hierarchy::child(model, shin, "anim_foot_shin_upper")?;
    let plate = hierarchy::child(model, shin, "geo_lg_upper_plate")?;
    let guard = hierarchy::unique(model, "anim_outer_guard_rotate")?;
    let outer = hierarchy::child(model, guard, "geo_outer_guard_rotate")?;
    for index in [plate, outer] {
        let node = model.nodes.get(index)?;
        if node.property("class") != Some("AnimatedJoint")
            || node.property("detach") != Some("True")
        {
            return None;
        }
    }
    let parts = [
        plate,
        outer,
        upper,
        hierarchy::child(model, shin, "anim_foot_shin_lower")?,
        hierarchy::child(model, upper, "anim_foot_shin_upper_fold")?,
    ];
    parts
        .iter()
        .all(|&id| pair::mesh(coarse, id).is_none())
        .then(|| parts.into())
}

fn piston(model: &Model, parent: usize, part: &str) -> Option<(usize, usize)> {
    let joint = hierarchy::child(model, parent, &format!("{part}_Anim"))?;
    Some((joint, hierarchy::child(model, joint, part)?))
}

fn mounts(model: &Model, coarse: &Lod) -> Option<BTreeSet<usize>> {
    let right = hierarchy::unique(model, "Vtol_Rear_Base_Right")?;
    let left = hierarchy::unique(model, "Vtol_Rear_Base_Left")?;
    let mut nodes = BTreeSet::new();
    for (side, base, pivot) in [
        ("Right", right, "Pivot_Base_Front_Right"),
        ("Left", left, "Piston_Pivot_Front_Left"),
    ] {
        let (front, front_base) = piston(model, base, &format!("Piston_Base_Front_{side}"))?;
        let (rear, rear_base) = piston(model, base, &format!("Piston_Base_Rear_{side}"))?;
        let mount = hierarchy::child(model, rear, &format!("vtol_rear_{side}_mount_Anim"))?;
        let parts = [
            front_base,
            rear_base,
            piston(model, front, pivot)?.1,
            piston(model, rear, &format!("Piston_Pivot_Rear_{side}"))?.1,
            piston(model, base, &format!("Base_Strut_{side}"))?.1,
            hierarchy::child(model, mount, &format!("Vtol_Platform_{side}"))?,
        ];
        if parts.iter().any(|&id| pair::mesh(coarse, id).is_some()) {
            return None;
        }
        // The simplified nacelle stops short of the platform even with the struts in place.
        let hinge = hierarchy::child(model, mount, &format!("vtol_rear_{side}_pivot"))?;
        let nacelle = hierarchy::child(model, hinge, &format!("Vtol_Rear_{side}"))?;
        pair::mesh(coarse, nacelle)?;
        nodes.extend(parts);
        nodes.insert(nacelle);
    }
    Some(nodes)
}

const WING_PREFIX: &str = "dbr_wing_";

fn wing_shells(model: &Model, coarse: &Lod) -> Option<BTreeSet<usize>> {
    let mut shells = BTreeSet::new();
    for (joint, side, retained, missing) in [
        (
            "anim_arm_top_right",
            "top_right",
            "002",
            &["003", "004", "005"][..],
        ),
        ("anim_arm_top_left", "top_left", "003", &["001", "002"][..]),
        (
            "anim_hinge_bottom_right",
            "bottom_right",
            "001",
            &["002"][..],
        ),
    ] {
        let parent = hierarchy::unique(model, joint)?;
        let piece = |suffix: &str| {
            hierarchy::child(
                model,
                parent,
                &format!("{WING_PREFIX}{side}_piece_{suffix}"),
            )
        };
        pair::mesh(coarse, piece(retained)?)?;
        for suffix in missing {
            let node = piece(suffix)?;
            if model.nodes.get(node)?.is_helper() || pair::mesh(coarse, node).is_some() {
                return None;
            }
            shells.insert(node);
        }
    }
    Some(shells)
}

fn shell_finish(mesh: &Mesh, library: &MaterialLibrary) -> bool {
    ["Stone_Primary", "Painted_Panel_Dark"].iter().all(|role| {
        mesh.submeshes.iter().any(|sub| {
            sub.index_count > 0
                && pair::opaque(library, sub.material_id)
                    .is_some_and(|name| name.eq_ignore_ascii_case(role))
                && library
                    .material(sub.material_id)
                    .is_some_and(|surface| surface.shader.eq_ignore_ascii_case("HardSurface"))
        })
    })
}

pub(super) enum Group {
    Arms(Arms),
    Cabin(lining::Cabin),
    Canopy(Canopy),
    SidePods(SidePods),
    Spoiler(Spoiler),
    UpperFlaps(UpperFlaps),
    Dorsal(Dorsal),
    Terrapin(Panels),
    Deck(Deck),
    Delta(Delta),
    Nose(Nose),
    Cladding(Cladding),
    Foredeck(Foredeck),
    Stern(Stern),
    Covers(Covers),
    Rails(Rails),
    Recess(Recess),
    Fairing(Fairing),
    OpenSkin(usize),
    Finish(usize),
    Supports(BTreeSet<usize>),
    Shoulder(Shoulder),
    Insert {
        node: usize,
        accepts: fn(&Mesh, &MaterialLibrary) -> bool,
    },
    Railen {
        panels: BTreeSet<usize>,
        body: usize,
    },
    Freelancer(Freelancer),
}

pub(super) fn find(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<Group> {
    if coarse.level == 1 {
        return panels::racer(model, library).map(Group::Finish);
    }
    if let Some(group) = Nose::find(model, coarse, library)
        .map(Group::Nose)
        .or_else(|| Recess::find(model, coarse, library).map(Group::Recess))
        .or_else(|| Rails::find(model, coarse, library).map(Group::Rails))
        .or_else(|| Spoiler::find(model, coarse, library).map(Group::Spoiler))
        .or_else(|| Canopy::find(model, coarse, library).map(Group::Canopy))
        .or_else(|| Cladding::fuselage(model, coarse).map(Group::Cladding))
    {
        return Some(group);
    }
    if coarse.level == 2 {
        return Covers::find(model, coarse, library)
            .map(Group::Covers)
            .or_else(|| Shoulder::find(model, coarse, library).map(Group::Shoulder));
    }
    if coarse.level != 3 {
        return None;
    }
    if let Some(group) = Fairing::find(model, coarse, library)
        .map(Group::Fairing)
        .or_else(|| hole::missing(model, coarse, library).map(Group::OpenSkin))
        .or_else(|| Delta::find(model, library).map(Group::Delta))
        .or_else(|| Panels::flaps(model, library).map(Group::Terrapin))
        .or_else(|| Dorsal::find(model, coarse, library).map(Group::Dorsal))
        .or_else(|| Foredeck::find(model, coarse, library).map(Group::Foredeck))
        .or_else(|| Stern::find(model, coarse, library).map(Group::Stern))
        .or_else(|| Cladding::find(model, coarse, library).map(Group::Cladding))
        .or_else(|| SidePods::find(model, library).map(Group::SidePods))
        .or_else(|| lining::missing(model, coarse, library).map(Group::Cabin))
    {
        return Some(group);
    }
    if UpperFlaps::matches(model, library) {
        return UpperFlaps::find(model, coarse, library).map(Group::UpperFlaps);
    }
    if let Some(arms) = Arms::detached(model, coarse, library) {
        return Some(Group::Arms(arms));
    }
    if let Some(group) = Freelancer::find(model, coarse) {
        return Some(Group::Freelancer(group));
    }
    if let Some(body) = windscreen::missing(model, coarse, library) {
        let panels = wing_shells(model, coarse).unwrap_or_default();
        return Some(Group::Railen { panels, body });
    }
    let nodes = covers(model, coarse)
        .or_else(|| mounts(model, coarse))
        .or_else(|| wing_shells(model, coarse))
        .or_else(|| split_panel::nacelles(model, coarse))?;
    for &index in &nodes {
        if model.nodes.get(index)?.is_helper() {
            return None;
        }
    }
    Some(Group::Supports(nodes))
}

// The cargo step requires LOD0 while its cabin needs LOD2. A lining can
// likewise require LOD1 alongside panels from LOD2.
pub(super) fn additional(
    model: &Model,
    level: &Lod,
    library: &MaterialLibrary,
) -> Option<(Group, u32)> {
    if level.level != 3 {
        return None;
    }
    if let Some(hull) = Cladding::additional(model, level, library) {
        return Some((Group::Cladding(hull), 2));
    }
    if let Some(deck @ (Deck::Bay | Deck::Spine)) = Deck::find(model) {
        return Some((Group::Deck(deck), 2));
    }
    if let Some(node) = steps::cabin(model, level, library) {
        let cabin = Group::Insert {
            node,
            accepts: steps::supported,
        };
        return Some((cabin, 2));
    }
    Shoulder::find(model, level, library).map(|panel| (Group::Shoulder(panel), 1))
}

impl Group {
    pub(super) const fn reference(&self, level: u32) -> u32 {
        match self {
            Self::Canopy(_)
            | Self::Spoiler(_)
            | Self::Rails(_)
            | Self::Nose(_)
            | Self::Cladding(Cladding::Fuselage { .. }) => 1,
            Self::Recess(group) => group.reference(level),
            _ => level.saturating_sub(1),
        }
    }

    pub(super) fn select(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        mut spare: usize,
    ) -> Option<BTreeSet<usize>> {
        let mut selected = BTreeSet::new();
        let mut include = |mut nodes: BTreeSet<usize>| {
            if let Some(extra) = cost(&nodes, model, coarse, fine, library).filter(|n| *n <= spare)
            {
                selected.append(&mut nodes);
                spare -= extra;
            }
        };
        match self {
            Self::Spoiler(fin) => return fin.replacements(model, coarse, fine, library, spare),
            Self::Canopy(pane) => return pane.replacements(model, coarse, fine, library, spare),
            Self::SidePods(pods) => return pods.replacements(model, coarse, fine, library, spare),
            Self::Nose(nose) => return nose.replacements(model, coarse, fine, library, spare),
            Self::Cabin(cabin) => return cabin.replacements(model, coarse, fine, library, spare),
            Self::Cladding(skin) => return skin.replacements(model, coarse, fine, library, spare),
            Self::UpperFlaps(flaps) => return flaps.restore(model, coarse, fine, library, spare),
            Self::Finish(id) => return panels::finish(model, id, coarse, fine, library, spare),
            Self::OpenSkin(node) => {
                let body = hole::restored(model, node, coarse, fine, library)?;
                include([body].into());
            }
            Self::Fairing(part) => part.restore(model, coarse, fine, library, include),
            Self::Arms(arms) => return arms.restored(model, coarse, fine, library, spare),
            Self::Covers(covers) => {
                return covers.replacements(model, coarse, fine, library, spare);
            }
            Self::Delta(delta) => return delta.replacements(model, coarse, fine, library, spare),
            Self::Deck(deck) => return deck.replacements(model, coarse, fine, library, spare),
            Self::Terrapin(flaps) => {
                return super::nacelles::replacements(flaps, model, coarse, fine, library, spare);
            }
            Self::Dorsal(panel) => return panel.replacements(model, coarse, fine, library, spare),
            Self::Recess(group) => return group.replacements(model, coarse, fine, library, spare),
            Self::Rails(rails) => return rails.replacements(model, coarse, fine, library, spare),
            Self::Stern(stern) => return stern.replacements(model, coarse, fine, library, spare),
            Self::Foredeck(deck) => return deck.replacements(model, coarse, fine, library, spare),
            Self::Shoulder(panel) => {
                let id = panel.replacement(coarse, fine, library, spare)?;
                return Some([id].into());
            }
            Self::Insert { node, accepts } => {
                if pair::mesh(fine, node).is_some_and(|mesh| accepts(mesh, library)) {
                    include(BTreeSet::from([node]));
                }
            }
            Self::Supports(nodes) => {
                include(nodes);
                deck::extend_mounts(&mut selected, model, coarse, fine, library, spare);
            }
            Self::Railen { panels, body } => {
                windscreen::restore(panels, body, fine, library, include);
            }
            Self::Freelancer(parts) => {
                parts.restore_wings(coarse, fine, library, include);
                if let Some(hull) = freelancer::hull(model, coarse, fine, library, spare) {
                    selected.extend(hull);
                }
            }
        }
        (!selected.is_empty()).then_some(selected)
    }
}

pub(super) fn cost(
    nodes: &BTreeSet<usize>,
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
) -> Option<usize> {
    if fine.level != 2 {
        return None;
    }
    if nodes.len() == split_panel::NACELLES.len()
        && nodes.iter().all(|&node| {
            model.nodes.get(node).is_some_and(|part| {
                split_panel::NACELLES
                    .iter()
                    .any(|id| id.eq_ignore_ascii_case(&part.name))
            })
        })
    {
        return split_panel::cost(nodes, coarse, fine, library);
    }
    let mut total = 0_usize;
    for &node in nodes {
        let original = pair::mesh(fine, node)?;
        let name = &model.nodes.get(node)?.name;
        if name
            .get(..WING_PREFIX.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(WING_PREFIX))
        {
            if !shell_finish(original, library) {
                return None;
            }
        } else if !original
            .submeshes
            .iter()
            .any(|sub| pair::opaque(library, sub.material_id).is_some())
        {
            return None;
        }
        let current = match pair::mesh(coarse, node) {
            Some(mesh) if pair::intact(mesh, original, library) => mesh.positions.len(),
            None if pair::usable(original, library) => 0,
            _ => return None,
        };
        total = total.checked_add(original.positions.len().checked_sub(current)?)?;
    }
    Some(total)
}
