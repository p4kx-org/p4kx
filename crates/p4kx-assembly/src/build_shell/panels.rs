// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Matches the outward faces of paired rigid flaps and rotating wings.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::coverage::compound::{self, Outside, Section};
use super::{hierarchy, pair};
use crate::world_box::node_chain;

const STRIPE: &str = "Panel_LF_Paint_Stripe_A";
const FLAP_LIBRARIES: [&str; 3] = [
    "objects/spaceships/ships/anvl/terrapin/anvl_terrapin_a",
    "objects/spaceships/ships/anvl/terrapin/anvl_terrapin_medic_a.mtl",
    "objects/spaceships/ships/anvl/terrapin/anvl_terrapin_medic_wikelo_a.mtl",
];

pub(super) enum Panels {
    Flaps([usize; 2]),
    StripedFlaps([usize; 2]),
    Wings([usize; 2]),
}

pub(super) fn section<'a>(
    model: &Model,
    node: usize,
    coarse: &'a Lod,
    fine: &'a Lod,
    library: &MaterialLibrary,
) -> Option<Section<'a>> {
    if coarse.level != 3 || fine.level != 2 {
        return None;
    }
    rigid(model, node, coarse, fine, library)
}

pub(super) fn rigid<'a>(
    model: &Model,
    node: usize,
    coarse: &'a Lod,
    fine: &'a Lod,
    library: &MaterialLibrary,
) -> Option<Section<'a>> {
    checked_section(model, node, coarse, fine, library, |_, _| false)
}

pub(super) fn checked_section<'a>(
    model: &Model,
    node: usize,
    coarse: &'a Lod,
    fine: &'a Lod,
    library: &MaterialLibrary,
    equivalent: impl Fn(u16, u16) -> bool,
) -> Option<Section<'a>> {
    let current = pair::mesh(coarse, node)?;
    let reference = pair::mesh(fine, node)?;
    if fine.level >= coarse.level
        || model.nodes.get(node)?.is_helper()
        || current.origin()?.lod != coarse.level
        || reference.origin()?.lod != fine.level
        || !pair::usable(current, library)
        || !pair::retains(current, reference, library, equivalent)
    {
        return None;
    }
    Some(Section {
        coarse: current,
        fine: reference,
        frame: node_chain(model, node)?,
    })
}

pub(super) fn racer(model: &Model, library: &MaterialLibrary) -> Option<usize> {
    if !model.name.eq_ignore_ascii_case("ORIG_M50.cga")
        || !library
            .path
            .eq_ignore_ascii_case("objects/spaceships/ships/orig/m50/orig_m50")
    {
        return None;
    }
    let root = hierarchy::unique(model, "ORIG_M50")?;
    hierarchy::child(model, root, "Body")
}

pub(super) fn finish(
    model: &Model,
    node: usize,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
    spare: usize,
) -> Option<BTreeSet<usize>> {
    let body = rigid(model, node, coarse, fine, library)?;
    if (coarse.level, fine.level) != (1, 0)
        || body.extra_vertices()? > spare
        || !pair::intact(body.fine, body.coarse, library)
    {
        return None;
    }
    let changed = super::coverage::finish::mirrored(
        &body,
        super::coverage::finish::DepthChange::Flush,
        |id| pair::two_sided(library, id, "metal_c"),
        |id| pair::two_sided(library, id, "metal_a"),
        |id| pair::opaque(library, id).is_some(),
    )?;
    changed.then_some([node].into())
}

fn striped(mesh: &Mesh, library: &MaterialLibrary) -> bool {
    mesh.submeshes
        .iter()
        .any(|range| range.index_count > 0 && pair::two_sided(library, range.material_id, STRIPE))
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
        Some(Self::Flaps([
            hierarchy::child(model, tail, "Flap_Top_left")?,
            hierarchy::child(model, tail, "Flap_Top_right")?,
        ]))
    }

    pub(super) fn striped_flaps(model: &Model, library: &MaterialLibrary) -> Option<Self> {
        if !model.name.eq_ignore_ascii_case("drak_marauder.cga")
            || !library.path.eq_ignore_ascii_case(
                "objects/spaceships/ships/drak/marauder/exterior/drak_marauder_ext",
            )
        {
            return None;
        }
        let body = hierarchy::unique(model, "body")?;
        let flap = |side: &str| {
            let joint = hierarchy::child(model, body, &format!("side_largeflap_{side}"))?;
            hierarchy::child(model, joint, &format!("flap_top_{side}"))
        };
        Some(Self::StripedFlaps([flap("left")?, flap("right")?]))
    }

    pub(super) fn wings(model: &Model) -> Option<Self> {
        let wing = |side: &str| {
            let pivot = hierarchy::unique(model, &format!("anim_wing_rotate_{side}"))?;
            hierarchy::child(model, pivot, &format!("wing_{side}"))
        };
        Some(Self::Wings([wing("left")?, wing("right")?]))
    }

    fn paint(&self, lib: &MaterialLibrary, id: u16) -> bool {
        match self {
            Self::Flaps(_) => {
                pair::two_sided(lib, id, "Panel_LF_Metal_A")
                    || pair::two_sided(lib, id, "Panel_LF_Paint_Tertiary_A")
            }
            Self::StripedFlaps(_) => {
                pair::two_sided(lib, id, "Panel_LF_Paint_Primary_A")
                    || pair::two_sided(lib, id, STRIPE)
            }
            Self::Wings(_) => pair::opaque(lib, id) == Some("metal_tilable_black_matte_camo"),
        }
    }

    fn backing(&self, lib: &MaterialLibrary, id: u16) -> bool {
        match self {
            Self::Flaps(_) => pair::opaque(lib, id) == Some("Panel_LF_Metal_Paint_B"),
            Self::StripedFlaps(_) => lib
                .material(id)
                .is_some_and(|m| m.name == "Damage_Internal_Structure_Alpha" && pair::masked(m)),
            Self::Wings(_) => {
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
        let (nodes, face) = match &self {
            Self::Flaps(nodes) | Self::StripedFlaps(nodes) => (*nodes, Outside::Upper),
            Self::Wings(nodes) => (*nodes, Outside::Lower),
        };
        for node in nodes {
            let panel_node = model.nodes.get(node)?;
            let part = match self {
                Self::StripedFlaps(_) => model.nodes.get(panel_node.parent?)?,
                _ => panel_node,
            };
            if part.property("class") != Some("AnimatedJoint")
                || part.property("detach") != Some("True")
            {
                return None;
            }
            let panel = section(model, node, coarse, fine, library)?;
            let paint = |id| self.paint(library, id);
            let backing = |id| self.backing(library, id);
            let restored = match self {
                Self::StripedFlaps(_) => {
                    !striped(panel.coarse, library)
                        && striped(panel.fine, library)
                        && compound::covered_gap(panel, paint, backing)?
                }
                _ => compound::outward(&[panel], paint, backing, face)?,
            };
            if !restored {
                return None;
            }
        }
        Some(nodes.into())
    }
}
