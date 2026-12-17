// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Keeps the connecting plate and paired engine housings closed on Gatac hulls.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::{coverage, hierarchy, pair, panels, supports};

const HYUN: &str = "Objects/Spaceships/Ships/GAMA/hyun/exterior/gama_hyun_ext";

pub(super) struct Guards(BTreeSet<usize>);

impl Guards {
    pub(super) fn find(model: &Model, coarse: &Lod) -> Option<Self> {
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
        for &id in &parts {
            if model.nodes.get(id)?.is_helper() || pair::mesh(coarse, id).is_some() {
                return None;
            }
        }
        Some(Self(parts.into()))
    }

    pub(super) fn restore(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        spare: usize,
    ) -> Option<BTreeSet<usize>> {
        supports::with_skin(
            self.0,
            spare,
            |nodes| supports::cost(nodes, model, coarse, fine, library),
            || housings(model, coarse, fine, library),
        )
    }
}

fn fills_gap(
    model: &Model,
    node: usize,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
) -> bool {
    let Some(section) = panels::section(model, node, coarse, fine, library) else {
        return false;
    };
    coverage::gap::restored(&section, |id| pair::opaque(library, id).is_some()) == Some(true)
}

fn missing(model: &Model, coarse: &Lod, fine: &Lod, parent: usize, name: &str) -> Option<usize> {
    let node = hierarchy::child(model, parent, name)?;
    if model.nodes.get(node)?.is_helper()
        || pair::mesh(coarse, node).is_some()
        || pair::mesh(fine, node)?.origin()?.lod != fine.level
    {
        return None;
    }
    Some(node)
}

fn sliding_panels(model: &Model, coarse: &Lod, fine: &Lod, body: usize) -> Option<BTreeSet<usize>> {
    let mut group = BTreeSet::new();
    for corner in ["left_lower", "left_upper", "right_lower", "right_upper"] {
        for part in ["hold", "plate"] {
            let name = format!("dbr_sliding_mechanism_stone_{part}_{corner}");
            group.insert(missing(model, coarse, fine, body, &name)?);
        }
    }
    Some(group)
}

pub(super) fn connection(
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
) -> Option<BTreeSet<usize>> {
    let body = hierarchy::unique(model, "body")?;
    let plate = hierarchy::child(model, body, "geo_connection_plating_a")?;
    if !fills_gap(model, plate, coarse, fine, library) {
        return None;
    }
    let mut group = BTreeSet::from([plate]);
    let rear = |name| missing(model, coarse, fine, body, name);
    if let (Some(frame), Some(panel)) = (rear("geo_metal_framing_rear_d"), rear("geo_rear")) {
        group.extend([frame, panel]);
    }
    if let Some(sliders) = sliding_panels(model, coarse, fine, body) {
        group.extend(sliders);
    }
    Some(group)
}

pub(super) fn body(
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
) -> Option<BTreeSet<usize>> {
    let hull = hierarchy::unique(model, "body")?;
    fills_gap(model, hull, coarse, fine, library).then(|| [hull].into())
}

fn housings(
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
) -> Option<BTreeSet<usize>> {
    if !model.name.eq_ignore_ascii_case("gama_hyun.cga") || !library.path.eq_ignore_ascii_case(HYUN)
    {
        return None;
    }
    let housing = |pivot, child| {
        let joint = hierarchy::unique(model, pivot)?;
        let id = hierarchy::child(model, joint, child)?;
        fills_gap(model, id, coarse, fine, library).then_some(id)
    };
    let flap = |pivot, child| missing(model, coarse, fine, hierarchy::unique(model, pivot)?, child);
    let mut group = BTreeSet::from([
        housing("anim_thruster_left", "geo_thruster_body_left")?,
        housing("anim_thruster_right", "geo_thruster_body_right")?,
    ]);
    if let (Some(left), Some(right)) = (
        flap("detach_thruster_flap_01_left", "geo_arm_flap_01_body_left"),
        flap(
            "detach_thruster_flap_01_right",
            "geo_arm_flap_01_body_right",
        ),
    ) {
        group.extend([left, right]);
    }
    Some(group)
}
