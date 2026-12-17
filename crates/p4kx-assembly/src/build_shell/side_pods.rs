// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Tests each outward nacelle face against its own recessed backing.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::coverage::compound::{self, Outside};
use super::{hierarchy, pair, panels};

const STANDARD: &str =
    "objects/spaceships/ships/rsi/constellation/constellation_base/rsi_constellation_ext";
const SPECIAL: &str = "objects/spaceships/ships/rsi/constellation/constellation_taurus/rsi_constellation_taurus_ext_wikelo_a.mtl";

pub(super) struct SidePods {
    left: [usize; 2],
    right: [usize; 2],
}

impl SidePods {
    pub(super) fn find(model: &Model, lib: &MaterialLibrary) -> Option<Self> {
        let phoenix = model
            .name
            .eq_ignore_ascii_case("rsi_constellation_gs_phoenix.cga");
        let taurus = model
            .name
            .eq_ignore_ascii_case("rsi_constellation_gs_taurus.cga");
        if !(phoenix || taurus)
            || !(lib.path.eq_ignore_ascii_case(STANDARD)
                || (taurus && lib.path.eq_ignore_ascii_case(SPECIAL)))
        {
            return None;
        }
        let body = hierarchy::unique(model, "body")?;
        let base = if phoenix {
            hierarchy::child(model, body, "Body_Bottom")?
        } else {
            body
        };
        let tail = hierarchy::child(model, body, "tail")?;
        let side = |suffix: &str| {
            let tower = hierarchy::child(model, tail, &format!("nacelle_tower_{suffix}"))?;
            Some([
                hierarchy::child(model, base, &format!("nacelle_bottom_{suffix}"))?,
                hierarchy::child(model, tower, &format!("nacelle_{suffix}"))?,
            ])
        };
        Some(Self {
            left: side("left")?,
            right: side("right")?,
        })
    }

    pub(super) fn replacements(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        lib: &MaterialLibrary,
        spare: usize,
    ) -> Option<BTreeSet<usize>> {
        let paint = |id| {
            matches!(
                pair::opaque(lib, id),
                Some(
                    "ext_hull_paint_a1"
                        | "ext_hull_paint_a2"
                        | "ext_hull_paint_b1"
                        | "ext_hull_paint_b2"
                        | "P_Paint_01"
                        | "P_Paint_02"
                        | "S_Paint_01"
                        | "S_Paint_02"
                )
            )
        };
        let backing = |id| pair::opaque(lib, id) == Some("pom_gubbins");
        let mut selected = BTreeSet::new();
        let mut cost = 0_usize;
        for (nodes, side) in [(self.left, Outside::Left), (self.right, Outside::Right)] {
            for node in nodes {
                let skin = panels::section(model, node, coarse, fine, lib)?;
                let vertices = skin.extra_vertices();
                if compound::outward(&[skin], paint, backing, side)? {
                    selected.insert(node);
                    cost = cost.checked_add(vertices?)?;
                }
            }
        }
        (!selected.is_empty() && cost <= spare).then_some(selected)
    }
}
