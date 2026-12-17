// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the upper wing flaps, tail underside, nacelle skins and nose roof.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use self::engines::Mount;
use super::coverage::compound::{self, Outside};
use super::{coverage, hierarchy, pair, panels, supports};
use crate::world_box::node_chain;

mod engines;

const EXTERIOR: &str = "objects/spaceships/ships/anvl/asgard/anvl_asgard_ext";
const COLLECTOR: &str = "objects/spaceships/ships/anvl/asgard/anvl_asgard_ext_wikelo_a.mtl";
const FLAP: &str = "Tertiary_rough_textured_painted";
const SKIN: &str = "Primairy_painted_tile_2";
const TILE: &str = "Primairy_painted_tile";
const PLASTIC: &str = "Secondary_rough_textured_plastic";

struct Side {
    flap: usize,
    wing: usize,
    detail: usize,
    lining: usize,
    decal: usize,
}

impl Side {
    fn find(model: &Model, tail: usize, side: &str, overlay: &str) -> Option<Self> {
        let wing = hierarchy::child(model, tail, &format!("wing_upper_{side}"))?;
        let flap = hierarchy::child(model, wing, &format!("mesh_wing_upper_{side}_flap"))?;
        let detail = hierarchy::child(model, wing, &format!("mesh_wing_upper_{side}_detail"))?;
        let lining = hierarchy::child(model, wing, &format!("dmg_wing_upper_{side}"))?;
        let decal = hierarchy::child(model, wing, overlay)?;
        Some(Self {
            flap,
            wing,
            detail,
            lining,
            decal,
        })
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

    const fn trim(&self) -> [usize; 3] {
        [self.detail, self.lining, self.decal]
    }

    fn trim_cost(
        &self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
    ) -> Option<usize> {
        let carries_trim = |lod| {
            Some(
                pair::mesh(lod, self.decal)?
                    .submeshes
                    .iter()
                    .any(|s| pair::opaque(library, s.material_id) == Some(PLASTIC)),
            )
        };
        if carries_trim(coarse)? || !carries_trim(fine)? {
            return None;
        }
        // Plastic and paint can move between the detail, lining and decal meshes.
        let nodes = self.trim();
        let retained = |old, _| {
            nodes.iter().any(|&node| {
                pair::mesh(fine, node)
                    .is_some_and(|mesh| mesh.submeshes.iter().any(|s| s.material_id == old))
            })
        };
        nodes.into_iter().try_fold(0_usize, |extra, node| {
            let trim = panels::checked_section(model, node, coarse, fine, library, retained)?;
            extra.checked_add(trim.extra_vertices()?)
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
            Side::find(model, tail, "left", "decal_wing_upper")?,
            Side::find(model, tail, "right", "decal_wing_upper_right")?,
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
        let tile = |id| pair::two_sided(library, id, TILE);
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

    fn nose_roof(
        &self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        spare: usize,
    ) -> Option<[usize; 2]> {
        let nose = hierarchy::unique(model, "Nose")?;
        if model.nodes.get(self.tail)?.parent != Some(nose) {
            return None;
        }
        let shell = hierarchy::child(model, nose, "Nose_Shell")?;
        let inside = hierarchy::child(model, nose, "dmg_Nose")?;
        let lining = panels::section(model, inside, coarse, fine, library)?;
        let paint = panels::checked_section(model, shell, coarse, fine, library, |old, new| {
            pair::two_sided(library, old, PLASTIC)
                && pair::two_sided(library, new, "Secondary_painted_tile")
        })?;
        let cost = paint
            .extra_vertices()?
            .checked_add(lining.extra_vertices()?)?;
        if cost > spare {
            return None;
        }
        let tile = |id| pair::two_sided(library, id, TILE);
        let backing = |id| {
            library.material(id).is_some_and(|m| {
                m.name == "internal_pom_alpha"
                    && m.shader.eq_ignore_ascii_case("Illum")
                    && m.flags.two_sided()
                    && pair::masked(m)
            })
        };
        compound::backed(&[paint, lining], tile, backing, Outside::Upper)?
            .then_some([shell, inside])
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
        let mut remaining = spare.checked_sub(cost)?;
        for side in &self.sides {
            remaining = remaining.checked_sub(side.trim_cost(model, coarse, fine, library)?)?;
            nodes.extend(side.trim());
        }
        if let Some(extra) = self.tail_cost(model, coarse, fine, library) {
            if let Some(spare) = remaining.checked_sub(extra) {
                remaining = spare;
                nodes.insert(self.tail);
            }
        } else if library.path.eq_ignore_ascii_case(COLLECTOR) {
            return None;
        }
        let wings = self.sides.each_ref().map(|side| side.wing);
        for mount in [Mount::Wings(wings), Mount::Nose] {
            if let Some((engines, spare)) = mount.restore(model, coarse, fine, library, remaining) {
                remaining = spare;
                nodes.extend(engines);
            }
        }
        if let Some(roof) = self.nose_roof(model, coarse, fine, library, remaining) {
            nodes.extend(roof);
        }
        Some(nodes)
    }
}
