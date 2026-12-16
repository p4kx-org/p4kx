// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the four swivelling Terrapin nacelles from their outboard sides.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::coverage::compound::{self, Outside};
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
    let remaining = spare.checked_sub(supports::cost(&selected, model, coarse, fine, library)?)?;
    if let Some(pods) = restored(model, coarse, fine, library, remaining) {
        selected.extend(pods);
    }
    Some(selected)
}

fn restored(
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
    mut spare: usize,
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
        for part in &parts {
            spare = spare.checked_sub(part.extra_vertices()?)?;
        }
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
