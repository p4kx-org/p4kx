// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Retains paired recesses and underside panels in rigid hulls.

mod cutlass;
mod pulse;

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::coverage::compound::{self, Outside, Section};
use super::pair::{self, Pair};
use super::{coverage, hierarchy, panels};

const DEFENDER: [&str; 1] = ["objects/spaceships/ships/banu/defender/banu_defender"];
const PULSE: [&str; 3] = [
    "objects/spaceships/ships/mrai/pulse/mrai_pulse_a.mtl",
    "objects/spaceships/ships/mrai/pulse/mrai_pulse_b.mtl",
    "objects/spaceships/ships/mrai/pulse/mrai_pulse_wikelo_a.mtl",
];
const SPIRIT: [&str; 2] = [
    "objects/spaceships/ships/crus/spirit/exterior/crus_spirit_ext",
    "objects/spaceships/ships/crus/spirit/exterior/crus_spirit_wikelo_a.mtl",
];
const CUTLASS: [&str; 2] = [
    "objects/spaceships/ships/drak/cutlass/cutlass_black/drak_cutlass_black",
    "objects/spaceships/ships/drak/cutlass/cutlass_black/drak_cutlass_black_camo_digi.mtl",
];

pub(super) enum Recess {
    Underside(Pair),
    Pod(Pair),
    Belly([usize; 2]),
    Fairings([usize; 2]),
    PipeFairings([usize; 2]),
    Outlets([usize; 2]),
}

fn present(mesh: &Mesh, library: &MaterialLibrary, name: &str) -> bool {
    mesh.submeshes.iter().any(|range| {
        range.index_count > 0
            && library
                .material(range.material_id)
                .is_some_and(|mat| mat.name == name)
    })
}

fn fairing(section: &Section<'_>, library: &MaterialLibrary) -> bool {
    ["engine", "glow"].into_iter().all(|role| {
        !present(section.coarse, library, role)
            && section.fine.submeshes.iter().any(|range| {
                let id = range.material_id;
                range.index_count > 0
                    && pair::opaque(library, id) == Some(role)
                    && library
                        .material(id)
                        .is_some_and(|m| m.shader == "Illum" && !m.flags.two_sided())
            })
    })
}

fn outlet(section: &Section<'_>, library: &MaterialLibrary) -> bool {
    let rim = "Alpha_Trim_Engine";
    !present(section.coarse, library, rim)
        && coverage::recess::open(
            section,
            |id| {
                library
                    .material(id)
                    .is_some_and(|m| m.name == rim && pair::masked(m))
            },
            |id| {
                matches!(
                    pair::opaque(library, id),
                    Some("HS_Panel_LF_Metal_B" | "HS_Panel_LF_Paint_Dark_A")
                )
            },
            |id| pair::two_sided(library, id, "HS_Panel_MF_Paint_Dark_A"),
        ) == Some(true)
}

#[must_use]
fn lining(library: &MaterialLibrary, id: u16) -> bool {
    library.material(id).is_some_and(|m| {
        matches!(
            m.name.as_str(),
            "Damage_Internal_Structure_Alpha" | "Damage_Internal_Tile_Alpha"
        ) && pair::masked(m)
    })
}

impl Recess {
    pub(super) fn find(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<Self> {
        if !matches!(coarse.level, 2 | 3) {
            return None;
        }
        let matches = |name: &str, paths: &[&str]| {
            model.name.eq_ignore_ascii_case(name)
                && paths.iter().any(|p| library.path.eq_ignore_ascii_case(p))
        };
        let group = if matches("mrai_pulse.cga", &PULSE) {
            let pair = if coarse.level == 3 {
                Pair::named(model, "nose", "dmg_body_front")?
            } else {
                Pair::named(model, "body", "dmg_body")?
            };
            Self::Underside(pair)
        } else if coarse.level == 3 && matches("BANU_Defender.cga", &DEFENDER) {
            Self::Pod(Pair::named(model, "Pod", "Pod_damage")?)
        } else if matches("crus_spirit.cga", &SPIRIT) {
            let body = hierarchy::unique(model, "body")?;
            Self::Outlets([
                hierarchy::child(model, body, "wing_base_left")?,
                hierarchy::child(model, body, "wing_base_right")?,
            ])
        } else if coarse.level == 3 {
            let group = if matches("DRAK_Cutlass_Black.cga", &CUTLASS) {
                Self::Fairings
            } else if cutlass::has_pipes(model, library) {
                Self::PipeFairings
            } else {
                return None;
            };
            let housing = |side: &str| {
                let base = hierarchy::unique(model, &format!("Thruster_Main_Base_{side}"))?;
                hierarchy::child(model, base, &format!("Thruster_Main_{side}"))
            };
            group([housing("Left")?, housing("Right")?])
        } else {
            return None;
        };
        for id in group.nodes() {
            if pair::mesh(coarse, id)?.origin()?.lod != coarse.level {
                return None;
            }
        }
        Some(group)
    }

    const fn nodes(&self) -> [usize; 2] {
        match self {
            Self::Underside(pair) | Self::Pod(pair) => pair.nodes(),
            Self::Fairings(nodes)
            | Self::PipeFairings(nodes)
            | Self::Outlets(nodes)
            | Self::Belly(nodes) => *nodes,
        }
    }

    pub(super) const fn reference(&self, level: u32) -> u32 {
        match self {
            Self::Outlets(_) => 1,
            _ => level.saturating_sub(1),
        }
    }

    fn adjacent(&self, model: &Model) -> Option<Self> {
        let Self::Pod(_) = self else {
            return None;
        };
        let body = hierarchy::unique(model, "Body")?;
        Some(Self::Belly([
            hierarchy::child(model, body, "Body_Panels_02")?,
            hierarchy::child(model, body, "Body_Damage")?,
        ]))
    }

    pub(super) fn replacements(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        mut spare: usize,
    ) -> Option<BTreeSet<usize>> {
        let mut selected = BTreeSet::new();
        if matches!(self, Self::PipeFairings(_))
            && let Some((body, cost)) = cutlass::body(model, coarse, fine, library, spare)
        {
            selected.insert(body);
            spare -= cost;
        }
        let restore_pulse = matches!(self, Self::Underside(_)) && coarse.level == 3;
        let other = self.adjacent(model);
        for group in [Some(self), other].into_iter().flatten() {
            if let Some(cost) = group.restored(model, coarse, fine, library, spare) {
                selected.extend(group.nodes());
                spare -= cost;
            }
        }
        if restore_pulse {
            pulse::restore(model, coarse, fine, library, spare, &mut selected);
        }
        (!selected.is_empty()).then_some(selected)
    }

    fn restored(
        &self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        spare: usize,
    ) -> Option<usize> {
        if fine.level != self.reference(coarse.level) {
            return None;
        }
        let nodes = self.nodes();
        let [a, b] = nodes.map(|node| panels::rigid(model, node, coarse, fine, library));
        let parts = [a?, b?];
        let cost = parts
            .iter()
            .try_fold(0_usize, |n, s| n.checked_add(s.extra_vertices()?))?;
        if cost > spare {
            return None;
        }
        let restored = match self {
            Self::Underside(_) => compound::outward(
                &parts,
                |id| pair::opaque(library, id) == Some("Panel_Tile_Paint_Dark_A"),
                |id| lining(library, id),
                Outside::Lower,
            )?,
            Self::Pod(_) | Self::Belly(_) => {
                let finish = if matches!(self, Self::Pod(_)) {
                    "Poly_SemiGloss"
                } else {
                    "Poly_Matte"
                };
                compound::backed(
                    &parts,
                    |id| pair::two_sided(library, id, finish),
                    |id| pair::opaque(library, id) == Some("Internal_Pom"),
                    Outside::Lower,
                )?
            }
            Self::Fairings(_) => parts.iter().all(|s| fairing(s, library)),
            Self::PipeFairings(_) => parts.iter().all(|s| cutlass::pipes(s, library)),
            Self::Outlets(_) => parts.iter().all(|s| outlet(s, library)),
        };
        restored.then_some(cost)
    }
}
