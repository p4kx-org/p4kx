// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Verifies a missing section against the corresponding exterior in the adjacent level.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::{coverage, hierarchy, hole, pair, panels};

const AVENGER: [&str; 2] = [
    "objects/spaceships/ships/aegs/avenger/aegs_avenger_exterior",
    r"objects\spaceships\ships\aegs\avenger\aegs_avenger_exterior_renegade.mtl",
];
const PITBULL: &str = "objects/spaceships/ships/drak/pitbull/exterior/drak_pitbull_ext";
const TIP: &str = "Panel_LF_Paint_Tertiary_C";

pub(super) enum OpenSkin {
    Triangle(usize),
    Nose(usize),
    Inset(usize),
    WingRoots { body: usize, wings: [usize; 2] },
}

impl OpenSkin {
    pub(super) fn find(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<Self> {
        if coarse.level != 3 {
            return None;
        }
        if model.name.eq_ignore_ascii_case("ANVL_Hornet_F7A_MK1.cga")
            && library.path.eq_ignore_ascii_case(
                "objects/spaceships/ships/anvl/hornet/f7a_mk1/anvl_hornet_f7_mk1_a.mtl",
            )
        {
            let root = hierarchy::unique(model, "ANVL_Hornet_F7A_MK1")?;
            return hierarchy::child(model, root, "Body").map(Self::Inset);
        }
        if model.name.eq_ignore_ascii_case("AEGS_Avenger.cga")
            && AVENGER
                .iter()
                .any(|path| library.path.eq_ignore_ascii_case(path))
        {
            let root = hierarchy::unique(model, "AEGS_Avenger")?;
            let nose = hierarchy::child(model, root, "Nose")?;
            let mesh = pair::mesh(coarse, nose)?;
            return mesh
                .submeshes
                .iter()
                .any(|s| {
                    s.index_count > 0 && pair::two_sided(library, s.material_id, "Black_Panels")
                })
                .then_some(Self::Nose(nose));
        }
        hole::missing(model, coarse, library).map(Self::Triangle)
    }

    pub(super) fn wing_roots(
        model: &Model,
        coarse: &Lod,
        library: &MaterialLibrary,
    ) -> Option<Self> {
        if model.name.eq_ignore_ascii_case("drak_pitbull.cga")
            && library.path.eq_ignore_ascii_case(PITBULL)
        {
            let root = hierarchy::unique(model, "drak_pitbull")?;
            let body = hierarchy::child(model, root, "body")?;
            let wing = |side: &str| {
                let pivot = hierarchy::unique(model, &format!("anim_wing_{side}"))?;
                let id = hierarchy::child(model, pivot, &format!("dbr_front_wing_{side}"))?;
                let node = model.nodes.get(id)?;
                let mesh = pair::mesh(coarse, id)?;
                let has_tip = mesh.submeshes.iter().any(|s| {
                    s.index_count > 0 && pair::opaque(library, s.material_id) == Some(TIP)
                });
                (!has_tip
                    && node.property("class") == Some("AnimatedJoint")
                    && node.property("detach") == Some("False"))
                .then_some(id)
            };
            return Some(Self::WingRoots {
                body,
                wings: [wing("right")?, wing("left")?],
            });
        }
        None
    }

    pub(super) fn restored(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
    ) -> Option<BTreeSet<usize>> {
        let section = |node| panels::section(model, node, coarse, fine, library);
        let opaque = |id| pair::opaque(library, id).is_some();
        match self {
            Self::Triangle(node) => {
                Some([hole::restored(model, node, coarse, fine, library)?].into())
            }
            Self::Inset(node) => coverage::finish::mirrored(
                &section(node)?,
                coverage::finish::DepthChange::Recessed,
                |id| pair::two_sided(library, id, "hull_metal_a"),
                |id| pair::two_sided(library, id, "metal_dark_semigloss"),
                opaque,
            )?
            .then_some([node].into()),
            Self::Nose(node) => {
                coverage::gap::deck(&section(node)?, opaque)?.then_some([node].into())
            }
            Self::WingRoots {
                body,
                wings: [right, left],
            } => {
                let stripe = |id| pair::two_sided(library, id, "Panel_LF_Paint_Stripe_B");
                let painted = coverage::finish::reflected(
                    &section(right)?,
                    &section(left)?,
                    coverage::finish::Area::BothTips,
                    stripe,
                    |id| pair::opaque(library, id) == Some(TIP),
                    opaque,
                )?;
                (painted && coverage::gap::deck(&section(body)?, opaque)?)
                    .then_some([body, right, left].into())
            }
        }
    }
}
