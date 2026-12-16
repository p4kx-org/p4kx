// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Keeps the two upper flaps and their supporting wing skins at a common detail level.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::{coverage, hierarchy, pair};
use crate::world_box::node_chain;

const EXTERIOR: &str = "objects/spaceships/ships/anvl/asgard/anvl_asgard_ext";
const FLAP: &str = "Tertiary_rough_textured_painted";
const SKIN: &str = "Primairy_painted_tile_2";

fn layered(library: &MaterialLibrary, id: u16, role: &str) -> bool {
    pair::opaque(library, id) == Some(role)
        && library.material(id).is_some_and(|m| m.flags.two_sided())
}

struct Side {
    flap: usize,
    wing: usize,
}

impl Side {
    fn find(model: &Model, tail: usize, side: &str) -> Option<Self> {
        let wing = hierarchy::child(model, tail, &format!("wing_upper_{side}"))?;
        let flap = hierarchy::child(model, wing, &format!("mesh_wing_upper_{side}_flap"))?;
        Some(Self { flap, wing })
    }

    fn intact(&self, model: &Model, lod: &Lod, library: &MaterialLibrary) -> bool {
        [(self.flap, FLAP), (self.wing, SKIN)]
            .into_iter()
            .all(|(node, role)| {
                model.nodes.get(node).is_some_and(|part| !part.is_helper())
                    && pair::mesh(lod, node).is_some_and(|mesh| {
                        mesh.origin().is_some_and(|source| source.lod == lod.level)
                            && pair::usable(mesh, library)
                            && mesh
                                .submeshes
                                .iter()
                                .any(|range| layered(library, range.material_id, role))
                    })
            })
    }

    fn restored(
        &self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
    ) -> Option<bool> {
        let flap = node_chain(model, self.flap)?;
        let wing = node_chain(model, self.wing)?;
        Some(coverage::upper::restored(
            [
                pair::mesh(coarse, self.flap)?,
                pair::mesh(coarse, self.wing)?,
            ],
            [pair::mesh(fine, self.flap)?, pair::mesh(fine, self.wing)?],
            [&flap, &wing],
            |id| layered(library, id, FLAP),
            |id| layered(library, id, SKIN),
        ))
    }
}

pub(super) struct UpperFlaps([Side; 2]);

impl UpperFlaps {
    pub(super) fn matches(model: &Model, library: &MaterialLibrary) -> bool {
        model.name.eq_ignore_ascii_case("anvl_asgard.cga")
            && library.path.eq_ignore_ascii_case(EXTERIOR)
    }

    pub(super) fn find(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<Self> {
        let tail = hierarchy::unique(model, "Tail")?;
        let sides = [
            Side::find(model, tail, "left")?,
            Side::find(model, tail, "right")?,
        ];
        sides
            .iter()
            .all(|side| side.intact(model, coarse, library))
            .then_some(Self(sides))
    }

    pub(super) fn restored(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
    ) -> Option<BTreeSet<usize>> {
        for side in &self.0 {
            if !side.intact(model, fine, library) || !side.restored(model, coarse, fine, library)? {
                return None;
            }
        }
        Some(
            self.0
                .into_iter()
                .flat_map(|side| [side.wing, side.flap])
                .collect(),
        )
    }
}
