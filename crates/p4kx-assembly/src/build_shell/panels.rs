// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Matches the outward faces of paired rigid flaps and rotating wings.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::coverage::compound::{self, Outside, Section};
use super::{hierarchy, pair};
use crate::world_box::node_chain;

const FLAP_LIBRARIES: [&str; 3] = [
    "objects/spaceships/ships/anvl/terrapin/anvl_terrapin_a",
    "objects/spaceships/ships/anvl/terrapin/anvl_terrapin_medic_a.mtl",
    "objects/spaceships/ships/anvl/terrapin/anvl_terrapin_medic_wikelo_a.mtl",
];

pub(super) struct Panels {
    nodes: [usize; 2],
    outside: Outside,
}

pub(super) fn section<'a>(
    model: &Model,
    node: usize,
    coarse: &'a Lod,
    fine: &'a Lod,
    library: &MaterialLibrary,
) -> Option<Section<'a>> {
    let current = pair::mesh(coarse, node)?;
    let reference = pair::mesh(fine, node)?;
    if coarse.level != 3
        || fine.level != 2
        || model.nodes.get(node)?.is_helper()
        || current.origin()?.lod != coarse.level
        || reference.origin()?.lod != fine.level
        || !pair::usable(current, library)
        || !pair::intact(current, reference, library)
    {
        return None;
    }
    Some(Section {
        coarse: current,
        fine: reference,
        frame: node_chain(model, node)?,
    })
}

impl Panels {
    pub(super) fn flaps(model: &Model, library: &MaterialLibrary) -> Option<Self> {
        if !model.name.eq_ignore_ascii_case("anvl_terrapin.cga")
            || !FLAP_LIBRARIES
                .iter()
                .any(|path| library.path.eq_ignore_ascii_case(path))
        {
            return None;
        }
        let tail = hierarchy::child(model, hierarchy::unique(model, "body")?, "tail")?;
        Some(Self {
            nodes: [
                hierarchy::child(model, tail, "Flap_Top_left")?,
                hierarchy::child(model, tail, "Flap_Top_right")?,
            ],
            outside: Outside::Upper,
        })
    }

    pub(super) fn wings(model: &Model) -> Option<Self> {
        let wing = |side: &str| {
            let pivot = hierarchy::unique(model, &format!("anim_wing_rotate_{side}"))?;
            hierarchy::child(model, pivot, &format!("wing_{side}"))
        };
        Some(Self {
            nodes: [wing("left")?, wing("right")?],
            outside: Outside::Lower,
        })
    }

    fn paint(&self, lib: &MaterialLibrary, id: u16) -> bool {
        match self.outside {
            Outside::Upper => {
                pair::two_sided(lib, id, "Panel_LF_Metal_A")
                    || pair::two_sided(lib, id, "Panel_LF_Paint_Tertiary_A")
            }
            Outside::Lower => pair::opaque(lib, id) == Some("metal_tilable_black_matte_camo"),
        }
    }

    fn backing(&self, lib: &MaterialLibrary, id: u16) -> bool {
        match self.outside {
            Outside::Upper => pair::opaque(lib, id) == Some("Panel_LF_Metal_Paint_B"),
            Outside::Lower => {
                pair::two_sided(lib, id, "Panel_LF_Metal_A")
                    || lib
                        .material(id)
                        .is_some_and(|m| m.name == "Damage_Internal_Tile_Alpha" && pair::masked(m))
            }
        }
    }

    pub(super) fn restored(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
    ) -> Option<BTreeSet<usize>> {
        for node in self.nodes {
            let part = model.nodes.get(node)?;
            if part.property("class") != Some("AnimatedJoint")
                || part.property("detach") != Some("True")
            {
                return None;
            }
            let panel = section(model, node, coarse, fine, library)?;
            if !compound::outward(
                &[panel],
                |id| self.paint(library, id),
                |id| self.backing(library, id),
                self.outside,
            )? {
                return None;
            }
        }
        Some(self.nodes.into())
    }
}
