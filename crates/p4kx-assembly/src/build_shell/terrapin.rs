// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Verifies the Terrapin's hinged panels, swivelling nacelles and underside.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::coverage::compound::{self, Outside};
use super::coverage::gap;
use super::pair::{self, Pair};
use super::{hierarchy, panels, supports};

fn lining(library: &MaterialLibrary, id: u16) -> bool {
    library.material(id).is_some_and(|m| {
        matches!(
            m.name.as_str(),
            "Damage_Internal_Tile" | "Damage_Internal_Tile_Alpha"
        ) && m.flags.two_sided()
            && m.shader.eq_ignore_ascii_case("Illum")
            && (pair::masked(m) || pair::opaque(library, id).is_some())
    })
}

fn nacelle(model: &Model, position: &str) -> Option<[usize; 2]> {
    let pivot = hierarchy::unique(model, &format!("anim_pivot_thruster_main_{position}"))?;
    let name = format!("terrapin_thruster_main_{position}");
    let nodes = Pair::named(model, &name, &format!("dmg_{name}"))?.nodes();
    let [shell, _] = nodes;
    let part = model.nodes.get(shell)?;
    (part.parent == Some(pivot)
        && part.property("class") == Some("AnimatedJoint")
        && part.property("detach") == Some("True"))
    .then_some(nodes)
}

pub(super) fn replacements(
    flaps: panels::Panels,
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
    spare: usize,
) -> Option<BTreeSet<usize>> {
    let mut selected = flaps.restored(model, coarse, fine, library)?;
    let mut remaining =
        spare.checked_sub(supports::cost(&selected, model, coarse, fine, library)?)?;
    let charge = |nodes: &BTreeSet<usize>, budget| {
        nodes.iter().try_fold(budget, |left: usize, &node| {
            let current = pair::mesh(coarse, node)?.positions.len();
            let original = pair::mesh(fine, node)?.positions.len();
            left.checked_sub(original.checked_sub(current)?)
        })
    };
    for group in [nacelles, nose, underside, front_legs, upper_vents, deck] {
        if let Some(nodes) = group(model, coarse, fine, library)
            && let Some(spare) = charge(&nodes, remaining)
        {
            selected.extend(nodes);
            remaining = spare;
        }
    }
    Some(selected)
}

fn nacelles(
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
) -> Option<BTreeSet<usize>> {
    let mut selected = BTreeSet::new();
    for (position, side) in [
        ("front_left", Outside::Left),
        ("rear_left", Outside::Left),
        ("front_right", Outside::Right),
        ("rear_right", Outside::Right),
    ] {
        let [shell, backing] = nacelle(model, position)?;
        let parts = [
            panels::section(model, shell, coarse, fine, library)?,
            panels::section(model, backing, coarse, fine, library)?,
        ];
        let paint = |id| {
            pair::two_sided(library, id, "Panel_LF_Paint_Primary_A")
                || pair::two_sided(library, id, "Panel_LF_Paint_Primary_B")
        };
        if !compound::outward(&parts, paint, |id| lining(library, id), side)? {
            return None;
        }
        selected.extend([shell, backing]);
    }
    Some(selected)
}

fn nose(
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
) -> Option<BTreeSet<usize>> {
    let pair = Pair::named(model, "nose", "dmg_nose")?.nodes();
    let [shell, liner] = pair;
    if model.nodes.get(shell)?.parent != Some(hierarchy::unique(model, "body")?) {
        return None;
    }
    let skin = panels::section(model, shell, coarse, fine, library)?;
    panels::section(model, liner, coarse, fine, library)?;
    gap::deck(&skin, |id| pair::opaque(library, id).is_some())?.then_some(pair.into())
}

fn underside(
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
) -> Option<BTreeSet<usize>> {
    let [shell, backing] = Pair::named(model, "Body_Bottom", "dmg_Body_Bottom")?.nodes();
    let section = |node| panels::section(model, node, coarse, fine, library);
    let panels = [section(shell)?, section(backing)?];
    let opaque = |id| pair::opaque(library, id).is_some();
    if model.nodes.get(shell)?.parent != Some(hierarchy::unique(model, "body")?)
        || !compound::backed(&panels, opaque, |id| lining(library, id), Outside::Lower)?
    {
        return None;
    }
    let mut group = BTreeSet::from([shell, backing]);
    for name in ["vent_flap_bottom_left", "vent_flap_bottom_right"] {
        let flap = hierarchy::child(model, shell, name)?;
        if !gap::flap(&section(flap)?, opaque)? {
            return None;
        }
        group.insert(flap);
    }
    Some(group)
}

fn structure(library: &MaterialLibrary, id: u16) -> bool {
    lining(library, id)
        || library.material(id).is_some_and(|m| {
            m.name == "Damage_Internal_Structure"
                && m.shader.eq_ignore_ascii_case("Illum")
                && m.flags.two_sided()
                && pair::masked(m)
        })
}

fn front_legs(
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
) -> Option<BTreeSet<usize>> {
    let body = hierarchy::unique(model, "body")?;
    let leg = |side: &str| {
        let name = format!("Front_{side}_leg");
        let shell = hierarchy::child(model, body, &name)?;
        let liner = hierarchy::child(model, shell, &format!("dmg_{name}"))?;
        Some([
            panels::section(model, shell, coarse, fine, library)?,
            panels::section(model, liner, coarse, fine, library)?,
        ])
    };
    let legs = [leg("left")?, leg("right")?];
    compound::paired(
        &legs,
        |id| pair::two_sided(library, id, "Panel_LF_Metal_A"),
        |id| structure(library, id),
        [Outside::Upper; 2],
    )?
    .then(|| legs.iter().flatten().map(|s| s.fine.node).collect())
}

fn upper_vents(
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
) -> Option<BTreeSet<usize>> {
    let mut group = BTreeSet::new();
    for (side, pivot) in [
        ("left", "pivot_vent_flap_left"),
        ("right", "pivot_vent_flap_top_right"),
    ] {
        let parent = hierarchy::unique(model, pivot)?;
        let flap = hierarchy::child(model, parent, &format!("mesh_vent_flap_top_{side}"))?;
        let lining = hierarchy::child(model, parent, &format!("dmg_vent_flap_top_{side}"))?;
        let skin = panels::section(model, flap, coarse, fine, library)?;
        panels::section(model, lining, coarse, fine, library)?;
        if !compound::outward(
            &[skin],
            |id| pair::two_sided(library, id, "Panel_LF_Metal_A"),
            |id| pair::two_sided(library, id, "Ext_Panel_Tile_Paint_Dark_B"),
            Outside::Upper,
        )? {
            return None;
        }
        group.extend([flap, lining]);
    }
    Some(group)
}

fn deck(
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
) -> Option<BTreeSet<usize>> {
    let [shell, backing] = Pair::named(model, "body", "dmg_body")?.nodes();
    let pair = [
        panels::section(model, shell, coarse, fine, library)?,
        panels::section(model, backing, coarse, fine, library)?,
    ];
    compound::backed(
        &pair,
        |id| pair::opaque(library, id).is_some(),
        |id| structure(library, id),
        Outside::Upper,
    )?
    .then_some([shell, backing].into())
}
