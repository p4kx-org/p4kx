// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks paired nacelle shells and their outward-facing damage layers.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use crate::build_shell::coverage::compound::{self, Outside};
use crate::build_shell::{hierarchy, pair, panels};

const PLASTIC: &str = "Secondary_rough_textured_plastic";

fn carries(mesh: &Mesh, library: &MaterialLibrary, role: &str) -> bool {
    mesh.submeshes.iter().any(|s| {
        s.index_count > 0
            && library
                .material(s.material_id)
                .is_some_and(|m| m.name == role && !m.hidden())
    })
}

fn light_cost(node: usize, coarse: &Lod, fine: &Lod, library: &MaterialLibrary) -> Option<usize> {
    let light = pair::mesh(fine, node)?;
    if light.origin()?.lod != fine.level
        || !pair::usable(light, library)
        || !carries(light, library, "glows")
    {
        return None;
    }
    let Some(old) = pair::mesh(coarse, node) else {
        return Some(light.positions.len());
    };
    if old.origin()?.lod != coarse.level
        || !pair::usable(old, library)
        || !old
            .submeshes
            .iter()
            .all(|s| pair::two_sided(library, s.material_id, PLASTIC))
    {
        return None;
    }
    light.positions.len().checked_sub(old.positions.len())
}

pub(super) enum Mount {
    Wings([usize; 2]),
    Nose,
}

impl Mount {
    pub(super) fn restore(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        mut spare: usize,
    ) -> Option<(BTreeSet<usize>, usize)> {
        if (coarse.level, fine.level) != (3, 2) {
            return None;
        }
        let mounts = match self {
            Self::Wings([left, right]) => [(left, "RL"), (right, "RR")],
            Self::Nose => {
                let nose = hierarchy::unique(model, "Nose")?;
                [(nose, "FL"), (nose, "FR")]
            }
        };
        let tile = |id| pair::two_sided(library, id, super::TILE);
        let plastic = |id| pair::two_sided(library, id, PLASTIC);
        let backing = |id| {
            library
                .material(id)
                .is_some_and(|m| m.name == "internal_pom" && m.flags.two_sided() && pair::masked(m))
        };
        let mut nodes = BTreeSet::new();
        for ((parent, position), side) in mounts.into_iter().zip([Outside::Left, Outside::Right]) {
            let engine = hierarchy::child(model, parent, &format!("Engine_{position}"))?;
            let name = format!("Engine_{position}_Split");
            let shell = hierarchy::child(model, engine, &name)?;
            let inside = hierarchy::child(model, shell, &format!("DM_{name}"))?;
            // The coarse nose substitutes plastic for the glowing panels and cable detail.
            let glow = |old, new| {
                matches!(self, Self::Nose)
                    && plastic(old)
                    && pair::two_sided(library, new, "engine_glows")
            };
            let paint = panels::checked_section(model, shell, coarse, fine, library, glow)?;
            let retained = |old, new| match self {
                Self::Wings(_) => {
                    tile(old) && paint.fine.submeshes.iter().any(|s| s.material_id == old)
                }
                Self::Nose => plastic(old) && pair::opaque(library, new) == Some("hoses_wire"),
            };
            let lining = panels::checked_section(model, inside, coarse, fine, library, retained)?;
            spare = spare.checked_sub(paint.extra_vertices()?)?;
            spare = spare.checked_sub(lining.extra_vertices()?)?;
            if matches!(self, Self::Nose) {
                let lamp = hierarchy::child(model, shell, &format!("Lights_{name}"))?;
                if model.nodes.get(lamp)?.is_helper()
                    || !carries(paint.coarse, library, PLASTIC)
                    || carries(paint.coarse, library, "engine_glows")
                    || !carries(paint.fine, library, "engine_glows")
                    || !carries(paint.fine, library, "glass_lights")
                {
                    return None;
                }
                spare = spare.checked_sub(light_cost(lamp, coarse, fine, library)?)?;
                nodes.insert(lamp);
            }
            if !compound::backed(&[paint, lining], tile, backing, side)? {
                return None;
            }
            nodes.extend([shell, inside]);
        }
        Some((nodes, spare))
    }
}
