// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;

use p4kx_model::Mesh;

use crate::{Issue, IssueKind, MountDiagnostic, Part, Placement};

const MAIN: &str = "AEGS_Javelin_Thruster_Main_01";
const ENGINE: &str = "Objects/Spaceships/Ships/AEGS/Javelin/Exteriors/AEGS_Javelin_Main_Engine.cga";
const SIDE: &str =
    "Objects/Spaceships/Ships/AEGS/Javelin/Exteriors/AEGS_Javelin_Main_Engine_Side.cga";
const TOP: &str =
    "Objects/Spaceships/Ships/AEGS/Javelin/Exteriors/AEGS_Javelin_Main_Engine_Top.cga";
const GRILLE_SLOT: u16 = 15;
const SUPPORT: &str =
    "Objects/Spaceships/Ships/AEGS/Javelin/Exteriors/AEGS_Javelin_Support_Engine.cga";

/// Keeps unanchored nose engines in the loadout without drawing them inside the habitation deck.
pub(super) fn omit_unmounted_engines(parts: &mut [Part], issues: &mut Vec<Issue>) {
    for part in parts {
        if matches!(
            part.path(),
            "hardpoint_sup_engine_nose_left" | "hardpoint_sup_engine_nose_right"
        ) && part.class_name() == "AEGS_Javelin_Thruster_Main_02"
            && matches!(part.placement(), Placement::Origin)
            && part.local().is_identity()
            && part
                .geometry()
                .is_some_and(|path| path.eq_ignore_ascii_case(SUPPORT))
            && part.model.is_some()
        {
            part.model = None;
            issues.push(Issue {
                path: part.path().to_owned(),
                name: part.class_name().to_owned(),
                kind: MountDiagnostic::EngineMountMissing.into(),
            });
        }
    }
}

fn expected(class: &str, helper: &str) -> Option<&'static str> {
    match (class, helper) {
        (
            "AEGS_Javelin_Thruster_Mav_Main_01_Aux_Side",
            "hardpoint_mav_thruster_left" | "hardpoint_mav_thruster_right",
        ) => Some(SIDE),
        (
            "AEGS_Javelin_Thruster_Mav_Main_01_Aux_Top",
            "hardpoint_mav_thruster_top_left"
            | "hardpoint_mav_thruster_top_right"
            | "hardpoint_mav_thruster_bottom_left"
            | "hardpoint_mav_thruster_bottom_right",
        ) => Some(TOP),
        _ => None,
    }
}

/// The twin grilles span both sides of the helper along the engine mesh's Y axis.
fn grille(mesh: &Mesh, [hx, hy, hz]: [f32; 3]) -> bool {
    const RADIUS: f32 = 4.0;
    const END: f32 = 3.0;
    const CENTRE: f32 = 0.75;
    let mut front = false;
    let mut back = false;
    let mut centre = false;
    for range in &mesh.submeshes {
        if range.material_id != GRILLE_SLOT || range.index_count < 3 {
            continue;
        }
        let end = range.first_index.saturating_add(range.index_count);
        let Some(indices) = mesh.indices.get(range.first_index..end) else {
            return false;
        };
        for &index in indices {
            let Some(&[a, b, c]) = mesh.positions.get(index as usize) else {
                return false;
            };
            let [dx, dy, dz] = [a - hx, b - hy, c - hz];
            let distance = dx.mul_add(dx, dy.mul_add(dy, dz * dz));
            if distance < RADIUS * RADIUS {
                front |= dy > END;
                back |= dy < -END;
                centre |= distance < CENTRE * CENTRE;
                if front && back && centre {
                    return true;
                }
            }
        }
    }
    false
}

fn integrated(owner: &Part, helper: &str, level: u32) -> Option<()> {
    if owner.is_hidden()
        || owner.class_name() != MAIN
        || !owner.geometry()?.eq_ignore_ascii_case(ENGINE)
    {
        return None;
    }
    let model = owner.model()?;
    let material = owner.materials().library()?.material(GRILLE_SLOT)?;
    if !material.name.eq_ignore_ascii_case("Black No Panel") || material.hidden() {
        return None;
    }
    let anchor = model.nodes.iter().find(|node| node.name == helper)?;
    let parent = anchor.parent?;
    if model.nodes.get(parent)?.name != "Main_Engine" {
        return None;
    }
    let lod = model.nearest_lod(level)?;
    lod.meshes
        .iter()
        .any(|mesh| mesh.node == parent && grille(mesh, anchor.transform.translation()))
        .then_some(())
}

/// Keeps the absent file visible when the active parent already draws its manoeuvring thruster.
pub(super) fn note(parts: &[Part], level: u32, issues: &mut [Issue]) {
    if !parts.iter().any(|part| part.class_name() == MAIN) {
        return;
    }
    let missing: HashMap<_, _> = parts
        .iter()
        .filter(|part| part.model().is_none() && !part.is_hidden())
        .map(|part| (part.path(), part))
        .collect();
    for issue in issues {
        let IssueKind::GeometryMissing { path } = &mut issue.kind else {
            continue;
        };
        let Some(part) = missing.get(issue.path.as_str()) else {
            continue;
        };
        let Placement::Helper(helper) = part.placement() else {
            continue;
        };
        if expected(part.class_name(), helper).is_some_and(|file| path.eq_ignore_ascii_case(file))
            && let Some(owner) = part.parent().and_then(|index| parts.get(index))
            && integrated(owner, helper, level).is_some()
        {
            issue.kind = MountDiagnostic::IntegratedThruster {
                path: std::mem::take(path),
                helper: helper.clone(),
            }
            .into();
        }
    }
}
