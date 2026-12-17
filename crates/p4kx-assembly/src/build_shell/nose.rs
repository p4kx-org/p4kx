// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks whether the simplified bow exposes its internal structure through the cladding.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::coverage::compound::{self, Outside, Section};
use super::{coverage, hierarchy, pair, panels};

const EXTERIOR: &str = "objects/spaceships/ships/misc/hull_a/misc_hull_a";
const PANEL: &str = "HS_Panel_Paint_Primary_A";
const FRAME: &str = "Damage_Internal_Structure";

pub(super) struct Nose {
    body: usize,
    bow: usize,
}

pub(super) fn body(model: &Model, library: &MaterialLibrary) -> Option<usize> {
    if !model.name.eq_ignore_ascii_case("MISC_Hull_A.cga")
        || !library.path.eq_ignore_ascii_case(EXTERIOR)
    {
        return None;
    }
    hierarchy::unique(model, "body")
}

pub(super) fn underside(sections: &[Section<'_>], library: &MaterialLibrary) -> Option<bool> {
    compound::outward(
        sections,
        |id| {
            pair::opaque(library, id).is_some_and(|s| s.starts_with("HS_Panel_Paint_"))
                && library.material(id).is_some_and(|m| m.flags.two_sided())
        },
        |id| pair::two_sided(library, id, "Damage_Internal_Tile"),
        Outside::Lower,
    )
}

impl Nose {
    pub(super) fn find(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<Self> {
        if !matches!(coarse.level, 2 | 3) {
            return None;
        }
        let body = body(model, library)?;
        let node = hierarchy::child(model, body, "nose")?;
        let mesh = pair::mesh(coarse, node)?;
        if model.nodes.get(node)?.is_helper()
            || mesh.origin()?.lod != coarse.level
            || !pair::usable(mesh, library)
        {
            return None;
        }
        [PANEL, FRAME]
            .into_iter()
            .all(|role| {
                mesh.submeshes.iter().any(|range| {
                    range.index_count > 0 && pair::two_sided(library, range.material_id, role)
                })
            })
            .then_some(Self { body, bow: node })
    }

    pub(super) fn replacements(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        spare: usize,
    ) -> Option<BTreeSet<usize>> {
        let panel = panels::rigid(model, self.bow, coarse, fine, library)?;
        // The seam moves the primary paint boundary between the bow and the body.
        let merged = |from, to| {
            pair::two_sided(library, from, "HS_Panel_Paint_Primary_B")
                && pair::two_sided(library, to, PANEL)
                && panel
                    .fine
                    .submeshes
                    .iter()
                    .any(|s| s.material_id == from && s.index_count > 0)
        };
        let centre = panels::checked_section(model, self.body, coarse, fine, library, merged)?;
        let cost = centre
            .extra_vertices()?
            .checked_add(panel.extra_vertices()?)?;
        if fine.level != 1 || cost > spare {
            return None;
        }
        let side = coarse.level == 3
            && coverage::side::restored(
                panel.coarse,
                panel.fine,
                |id| pair::two_sided(library, id, PANEL),
                |id| pair::two_sided(library, id, FRAME),
            );
        (side || underside(&[panel, centre], library)?).then_some([self.bow, self.body].into())
    }
}
