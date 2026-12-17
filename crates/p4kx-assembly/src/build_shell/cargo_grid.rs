// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Matches the load bed and its surface markings as one rigid assembly.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::{coverage, hierarchy, pair, panels};

const LIBRARY: &str = "objects/spaceships/ships/drak/golem_ox/drak_golem_ox";

pub(super) struct CargoGrid {
    bed: usize,
    markings: usize,
}

fn damage(library: &MaterialLibrary, id: u16) -> bool {
    pair::two_sided(library, id, "Damage_Internal_Tile")
}

fn has_damage(mesh: &Mesh, library: &MaterialLibrary) -> bool {
    mesh.submeshes
        .iter()
        .any(|sub| sub.index_count > 0 && damage(library, sub.material_id))
}

impl CargoGrid {
    pub(super) fn find(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<Self> {
        if coarse.level != 3
            || !model.name.eq_ignore_ascii_case("drak_golem_ox.cga")
            || !library.path.eq_ignore_ascii_case(LIBRARY)
        {
            return None;
        }
        let body = hierarchy::unique(model, "body")?;
        let rear = hierarchy::child(model, body, "m_body_rear")?;
        let bed = hierarchy::child(model, rear, "m_cargo_grid")?;
        let markings = hierarchy::child(model, bed, "decpom_cargo_grid")?;
        for node in [bed, markings] {
            let mesh = pair::mesh(coarse, node)?;
            if mesh.origin()?.lod != coarse.level || !has_damage(mesh, library) {
                return None;
            }
        }
        Some(Self { bed, markings })
    }

    pub(super) fn replacements(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        spare: usize,
    ) -> Option<BTreeSet<usize>> {
        if fine.level != 2 {
            return None;
        }
        let checked = |node, role: &str| {
            let mask = |id| {
                library
                    .material(id)
                    .is_some_and(|m| m.name == role && pair::masked(m))
            };
            let section =
                panels::checked_section(model, node, coarse, fine, library, |old, new| {
                    damage(library, old) && mask(new)
                })?;
            let present = section
                .fine
                .submeshes
                .iter()
                .any(|sub| sub.index_count > 0 && mask(sub.material_id));
            (present && !has_damage(section.fine, library)).then_some(section)
        };
        let bed = checked(self.bed, "Trim_Grate")?;
        let markings = checked(self.markings, "Decal_Glow_Unlinked")?;
        let extra = bed
            .extra_vertices()?
            .checked_add(markings.extra_vertices()?)?;
        let frame = |id| {
            matches!(
                pair::opaque(library, id),
                Some("Trim_A" | "Panel_LF_Paint_Dark_Glossy")
            )
        };
        (extra <= spare && coverage::gap::deck(&bed, frame)?)
            .then(|| BTreeSet::from([self.bed, self.markings]))
    }
}
