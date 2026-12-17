// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Keeps the upper wing flaps with their supporting skins and checks the tail underside.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::{coverage, hierarchy, pair, panels, supports};
use crate::world_box::node_chain;

const EXTERIOR: &str = "objects/spaceships/ships/anvl/asgard/anvl_asgard_ext";
const COLLECTOR: &str = "objects/spaceships/ships/anvl/asgard/anvl_asgard_ext_wikelo_a.mtl";
const FLAP: &str = "Tertiary_rough_textured_painted";
const SKIN: &str = "Primairy_painted_tile_2";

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
                                .any(|range| pair::two_sided(library, range.material_id, role))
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
            |id| pair::two_sided(library, id, FLAP),
            |id| pair::two_sided(library, id, SKIN),
        ))
    }
}

pub(super) struct UpperFlaps {
    tail: usize,
    sides: [Side; 2],
}

impl UpperFlaps {
    pub(super) fn matches(model: &Model, library: &MaterialLibrary) -> bool {
        model.name.eq_ignore_ascii_case("anvl_asgard.cga")
            && (library.path.eq_ignore_ascii_case(EXTERIOR)
                || library.path.eq_ignore_ascii_case(COLLECTOR))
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
            .then_some(Self { tail, sides })
    }

    fn tail_cost(
        &self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
    ) -> Option<usize> {
        let tile = |id| pair::two_sided(library, id, "Primairy_painted_tile");
        let skin = |id| pair::two_sided(library, id, "paint_cream_2");
        let panel =
            panels::checked_section(model, self.tail, coarse, fine, library, |old, new| {
                tile(old) && skin(new)
            })?;
        if panel
            .fine
            .submeshes
            .iter()
            .any(|range| tile(range.material_id))
            || !coverage::finish::covered_underside(&panel, tile, skin, |id| {
                pair::opaque(library, id).is_some()
            })?
        {
            return None;
        }
        panel.extra_vertices()
    }

    pub(super) fn restore(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        spare: usize,
    ) -> Option<BTreeSet<usize>> {
        let mut nodes = BTreeSet::new();
        for side in &self.sides {
            if !side.intact(model, fine, library) || !side.restored(model, coarse, fine, library)? {
                return None;
            }
            nodes.extend([side.wing, side.flap]);
        }
        let cost = supports::cost(&nodes, model, coarse, fine, library)?;
        let remaining = spare.checked_sub(cost)?;
        if let Some(extra) = self.tail_cost(model, coarse, fine, library) {
            if extra <= remaining {
                nodes.insert(self.tail);
            }
        } else if library.path.eq_ignore_ascii_case(COLLECTOR) {
            return None;
        }
        Some(nodes)
    }
}
