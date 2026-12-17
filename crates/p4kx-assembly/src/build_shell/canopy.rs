// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Separates overlapping cockpit panes and checks the surrounding painted deck.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::coverage::{compound, glazing};
use super::{hierarchy, pair, panels, windscreen};

const EXTERIOR: &str = "objects/spaceships/ships/orig/m80/exterior/orig_m80_ext.mtl";
const PANES: [&str; 2] = ["Glass_A_RTO_NoBlur", "Glass_Cockpit_RTO_NearBlur"];

pub(super) struct Canopy {
    body: usize,
    window: usize,
    nose: usize,
}

impl Canopy {
    pub(super) fn find(model: &Model, coarse: &Lod, lib: &MaterialLibrary) -> Option<Self> {
        if !matches!(coarse.level, 2 | 3)
            || !model.name.eq_ignore_ascii_case("orig_m80.cga")
            || !lib.path.eq_ignore_ascii_case(EXTERIOR)
        {
            return None;
        }
        let root = hierarchy::unique(model, "orig_m80")?;
        let body = hierarchy::child(model, root, "body")?;
        let window = hierarchy::child(model, body, "canopy")?;
        let shell = pair::mesh(coarse, window)?;
        let nose = hierarchy::child(model, body, "nose")?;
        PANES
            .iter()
            .all(|name| windscreen::has_pane(shell, lib, name))
            .then_some(Self { body, window, nose })
    }

    pub(super) fn replacements(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        lib: &MaterialLibrary,
        spare: usize,
    ) -> Option<BTreeSet<usize>> {
        if fine.level != 1 {
            return None;
        }
        // The lowest level shares the deck's masked trim with the rim of the canopy.
        let rim = |a, b| {
            coarse.level == 3
                && lib
                    .material(a)
                    .is_some_and(|m| m.name == "Damage_Internal_Tile_Alpha" && pair::masked(m))
                && lib
                    .material(b)
                    .is_some_and(|m| m.name == "trim_window_frits" && pair::masked(m))
                && pair::mesh(fine, self.body).is_some_and(|mesh| {
                    mesh.submeshes
                        .iter()
                        .any(|r| r.material_id == a && r.index_count > 0)
                })
        };
        let pane = panels::checked_section(model, self.window, coarse, fine, lib, rim)?;
        let deck = panels::rigid(model, self.body, coarse, fine, lib)?;
        let nose = panels::rigid(model, self.nose, coarse, fine, lib)?;
        let cost = pane
            .extra_vertices()?
            .checked_add(deck.extra_vertices()?)?
            .checked_add(nose.extra_vertices()?)?;
        let paint = |id| {
            matches!(
                pair::opaque(lib, id),
                Some(
                    "Panel_LF_Paint_Primary_A"
                        | "Panel_LF_Paint_Primary_B"
                        | "Panel_LF_Paint_Secondary_A"
                        | "Panel_LF_Paint_Secondary_B"
                        | "Panel_LF_Paint_Tertiary_A"
                )
            )
        };
        let inside = |id| {
            matches!(
                pair::opaque(lib, id),
                Some("Damage_Internal_Tile" | "Damage_Internal_Structure")
            )
        };
        let [outer, inner] = PANES;
        let glass = |name| move |id| lib.material(id).is_some_and(|m| m.name == name);
        if cost > spare
            || !glazing::separated(&pane, glass(outer), glass(inner))?
            || !compound::upper_seam(&[deck, nose], paint, inside)?
        {
            return None;
        }
        Some([self.window, self.body, self.nose].into())
    }
}
