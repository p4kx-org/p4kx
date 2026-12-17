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
    for group in [nacelles, nose, underside] {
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
