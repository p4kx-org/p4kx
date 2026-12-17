// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks rigid hull skins against their lining and matching panels.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::coverage::compound::{self, Outside};
use super::{coverage, hierarchy, nose, pair, panels};

const SCOOTER: [&str; 3] = [
    "objects/spaceships/ships/orig/x1/orig_x1_a",
    "objects/spaceships/ships/orig/x1/orig_x1_b.mtl",
    "objects/spaceships/ships/orig/x1/orig_x1_c.mtl",
];
const RACER: &str = "objects/spaceships/ships/misc/fury/misc_fury_lx";

pub(super) enum Cladding {
    Scooter(pair::Pair),
    Fins,
    Fuselage {
        bow: pair::Pair,
        stern: pair::Pair,
    },
    WingTops([pair::Pair; 2]),
    UpperWings {
        wings: [pair::Pair; 2],
        flaps: [pair::Pair; 2],
    },
    Tail(usize),
}

fn anchored(
    model: &Model,
    level: &Lod,
    anchor: &str,
    skin: &str,
    lining: &str,
) -> Option<pair::Pair> {
    let panel = pair::Pair::named(model, skin, lining)?;
    let [outer, _] = panel.nodes();
    if model.nodes.get(outer)?.parent != Some(hierarchy::unique(model, anchor)?) {
        return None;
    }
    for node in panel.nodes() {
        if pair::mesh(level, node)?.origin()?.lod != level.level {
            return None;
        }
    }
    Some(panel)
}

impl Cladding {
    pub(super) fn fuselage(model: &Model, coarse: &Lod) -> Option<Self> {
        if !matches!(coarse.level, 2 | 3) || !model.name.eq_ignore_ascii_case("ORIG_300I.cga") {
            return None;
        }
        let bow = pair::Pair::named(model, "nose", "damage_nose")?;
        let stern = anchored(model, coarse, "nose", "tail", "damage_tail")?;
        Some(Self::Fuselage { bow, stern })
    }

    pub(super) fn find(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<Self> {
        if model.name.eq_ignore_ascii_case("mrai_guardian_mx.cga") {
            let wing = |side: &str| {
                anchored(
                    model,
                    coarse,
                    &format!("pivot_wing_rear_top_{side}"),
                    &format!("geo_guardian_mx_wing_top_{side}"),
                    &format!("dmg_guardian_mx_wing_top_{side}"),
                )
            };
            let flap = |side: &str| {
                anchored(
                    model,
                    coarse,
                    &format!("anim_wing_top_back_flap_02_{side}"),
                    &format!("geo_flap_02_wing_top_{side}"),
                    &format!("dmg_flap_02_wing_top_{side}"),
                )
            };
            return Some(Self::UpperWings {
                wings: [wing("left")?, wing("right")?],
                flaps: [flap("left")?, flap("right")?],
            });
        }
        if model.name.eq_ignore_ascii_case("ORIG_X1.cga")
            && SCOOTER.iter().any(|p| library.path.eq_ignore_ascii_case(p))
        {
            let pair = pair::Pair::named(model, "body", "dmg_body")?;
            let [_, lining] = pair.nodes();
            return (pair::mesh(coarse, lining)?.origin()?.lod == coarse.level)
                .then_some(Self::Scooter(pair));
        }
        if !model.name.eq_ignore_ascii_case("MISC_Fury_LX.cga")
            || !library.path.eq_ignore_ascii_case(RACER)
        {
            return None;
        }
        let panel = hierarchy::unique(model, "Mesh_Wing_Bottom_Left")?;
        (pair::mesh(coarse, panel)?.origin()?.lod == coarse.level).then_some(Self::Fins)
    }

    pub(super) fn additional(
        model: &Model,
        coarse: &Lod,
        library: &MaterialLibrary,
    ) -> Option<Self> {
        if model.name.eq_ignore_ascii_case("ORIG_300I.cga") {
            let wing = |side: &str| {
                anchored(
                    model,
                    coarse,
                    &format!("wing_{side}_bottom"),
                    &format!("wing_{side}_top"),
                    &format!("damage_wing_{side}_top"),
                )
            };
            return Some(Self::WingTops([wing("left")?, wing("right")?]));
        }
        nose::body(model, library)?;
        let piston = hierarchy::unique(model, "piston_02_geo")?;
        let tail = hierarchy::child(model, piston, "tail_geo_ANIM")?;
        Some(Self::Tail(tail))
    }

    pub(super) fn replacements(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        mut spare: usize,
    ) -> Option<BTreeSet<usize>> {
        let valid = match self {
            Self::Fuselage { .. } => matches!((coarse.level, fine.level), (2 | 3, 1)),
            _ => (coarse.level, fine.level) == (3, 2),
        };
        if !valid {
            return None;
        }
        let levels = Levels {
            model,
            coarse,
            fine,
            library,
        };
        match self {
            Self::Tail(tail) => {
                let stern = levels.section(tail)?;
                (stern.extra_vertices()? <= spare && nose::underside(&[stern], library)?)
                    .then_some([tail].into())
            }
            Self::Fins => levels.fins(spare),
            Self::Fuselage { bow, stern } => levels.fuselage(bow, stern, spare),
            Self::WingTops(wings) => levels.underside(
                &wings,
                "hull_a",
                |id| pair::opaque(library, id) == Some("internal_mesh"),
                &mut spare,
            ),
            Self::UpperWings { wings, flaps } => {
                let paint = "Tilable_Paint_Glossy_Dark_A";
                let mut nodes = levels.underside(
                    &wings,
                    paint,
                    |id| pair::opaque(library, id) == Some("Damage_Internal_Tile"),
                    &mut spare,
                )?;
                let lining = |id| {
                    library
                        .material(id)
                        .is_some_and(|m| m.name == "Damage_Internal_Tile_Alpha" && pair::masked(m))
                };
                nodes.extend(levels.underside(&flaps, paint, lining, &mut spare)?);
                Some(nodes)
            }
            Self::Scooter(pair) => levels.scooter(pair, spare),
        }
    }
}

struct Levels<'a> {
    model: &'a Model,
    coarse: &'a Lod,
    fine: &'a Lod,
    library: &'a MaterialLibrary,
}

impl Levels<'_> {
    fn section(&self, node: usize) -> Option<compound::Section<'_>> {
        panels::rigid(self.model, node, self.coarse, self.fine, self.library)
    }

    fn fuselage(
        &self,
        bow: pair::Pair,
        stern: pair::Pair,
        spare: usize,
    ) -> Option<BTreeSet<usize>> {
        let [outer, inner] = bow.nodes();
        let body = self.section(outer)?;
        let remaining = spare
            .checked_sub(body.extra_vertices()?)?
            .checked_sub(self.section(inner)?.extra_vertices()?)?;
        let surface = |id| pair::opaque(self.library, id);
        if body
            .coarse
            .submeshes
            .iter()
            .any(|s| surface(s.material_id) == Some("metal_med"))
            || !coverage::finish::mirrored(
                &body,
                coverage::finish::DepthChange::Flush,
                |id| surface(id) == Some("metal_dark"),
                |id| surface(id) == Some("metal_med"),
                |id| surface(id).is_some(),
            )?
        {
            return None;
        }
        let [tail, lining] = stern.nodes();
        let panel = self.section(tail)?;
        let backing = self.section(lining)?;
        remaining
            .checked_sub(panel.extra_vertices()?)?
            .checked_sub(backing.extra_vertices()?)?;
        compound::overlapped(
            [panel, backing],
            body,
            |id| {
                matches!(
                    surface(id),
                    Some(
                        "hull_a"
                            | "hull_b"
                            | "hull_c"
                            | "hull_d"
                            | "metal_dark"
                            | "metal_med"
                            | "metal_atlas"
                    )
                )
            },
            |id| surface(id) == Some("internal_pom"),
            Outside::Lower,
        )?
        .then_some([outer, inner, tail, lining].into())
    }

    fn underside(
        &self,
        panels: &[pair::Pair],
        finish: &str,
        backing: impl Fn(u16) -> bool,
        spare: &mut usize,
    ) -> Option<BTreeSet<usize>> {
        let mut nodes = BTreeSet::new();
        for panel in panels {
            let [outer, inner] = panel.nodes();
            let parts = [self.section(outer)?, self.section(inner)?];
            for part in &parts {
                *spare = spare.checked_sub(part.extra_vertices()?)?;
            }
            if !compound::backed(
                &parts,
                |id| pair::opaque(self.library, id) == Some(finish),
                &backing,
                Outside::Lower,
            )? {
                return None;
            }
            nodes.extend([outer, inner]);
        }
        Some(nodes)
    }

    fn scooter(&self, pair: pair::Pair, mut spare: usize) -> Option<BTreeSet<usize>> {
        let [body, lining] = pair.nodes();
        let mut panel = self.section(body)?;
        panel.fine = panel.coarse;
        let insert = self.section(lining)?;
        let cost = insert.extra_vertices()?;
        let mut nodes = BTreeSet::new();
        if cost <= spare
            && compound::backed(
                &[panel, insert],
                |id| pair::opaque(self.library, id) == Some("Panel_Tile_Paint_Dark_B"),
                |id| {
                    self.library
                        .material(id)
                        .is_some_and(|m| m.name == "Damage_Internal_Tile_Alpha" && pair::masked(m))
                },
                Outside::Lower,
            )?
        {
            nodes.insert(lining);
            spare -= cost;
        }
        if let Some(tail) = self.tail_finish(spare) {
            nodes.extend(tail);
        }
        (!nodes.is_empty()).then_some(nodes)
    }

    fn tail_finish(&self, mut spare: usize) -> Option<BTreeSet<usize>> {
        let tail = hierarchy::unique(self.model, "tail")?;
        let mut nodes = BTreeSet::new();
        // The tint boundary crosses a detachable seam. Compare both halves before moving it.
        let mut segment = |name: &str, suffix: &str, parent| {
            let outer = hierarchy::child(self.model, parent, &format!("tail_wing_{name}{suffix}"))?;
            let inner =
                hierarchy::child(self.model, outer, &format!("dmg_tail_wing_{name}{suffix}"))?;
            nodes.extend([outer, inner]);
            Some(outer)
        };
        let right = segment("right", "", tail)?;
        let left = segment("left", "", tail)?;
        let right_tip = segment("right", "_break", right)?;
        let left_tip = segment("left", "_break", left)?;
        for side in ["right", "left"] {
            nodes.insert(hierarchy::child(
                self.model,
                tail,
                &format!("tail_top_fins_{side}"),
            )?);
        }
        for &node in &nodes {
            spare = spare.checked_sub(self.section(node)?.extra_vertices()?)?;
        }
        for (outer, mirror) in [(right, left), (right_tip, left_tip)] {
            if !coverage::finish::reflected(
                &self.section(outer)?,
                &self.section(mirror)?,
                coverage::finish::Area::RightPanel(Outside::Upper),
                |id| pair::opaque(self.library, id) == Some("Tint_F"),
                |id| pair::opaque(self.library, id) == Some("Tint_E"),
                |id| pair::opaque(self.library, id).is_some(),
            )? {
                return None;
            }
        }
        Some(nodes)
    }

    fn fins(&self, mut spare: usize) -> Option<BTreeSet<usize>> {
        let mut nodes = BTreeSet::new();
        for (row, outside) in [("Top", Outside::Upper), ("Bottom", Outside::Lower)] {
            let mut fin = |side: &str| {
                let name = format!("{row}_{side}");
                let hinge = hierarchy::unique(self.model, &format!("ANIM_Wing_{name}"))?;
                let panel = hierarchy::child(self.model, hinge, &format!("Mesh_Wing_{name}"))?;
                let lining = hierarchy::child(self.model, panel, &format!("DMG_Mesh_Wing_{name}"))?;
                let parts = [self.section(panel)?, self.section(lining)?];
                for part in &parts {
                    spare = spare.checked_sub(part.extra_vertices()?)?;
                    nodes.insert(part.coarse.node);
                }
                Some(parts)
            };
            let pair = [fin("Left")?, fin("Right")?];
            if !compound::paired(
                &pair,
                |id| {
                    pair::opaque(self.library, id).is_some_and(|s| {
                        s.starts_with("HS_Panel_Paint_") || s == "HS_Tiled_Metal_A"
                    })
                },
                |id| pair::two_sided(self.library, id, "Damage_Internal_Structure"),
                [outside; 2],
            )? {
                return None;
            }
        }
        Some(nodes)
    }
}
