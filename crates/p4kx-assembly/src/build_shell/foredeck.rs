// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Matches the three joined deck sections whose inner skins cover the paint backs.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::coverage::backing;
use super::pair::{self, Pair};
use super::supports;

#[cfg(test)]
mod tests;

const PAINT: [&str; 4] = [
    "EXT_Paint_MF_Primary",
    "EXT_Paint_LF_Primary",
    "EXT_Paint_LF_Secondary",
    "EXT_Paint_LF_Dark_Tertiary",
];

/// The adjoining hull sections and their uniquely parented backing nodes.
pub(super) struct Foredeck([Pair; 3]);

fn paint(library: &MaterialLibrary, id: u16) -> Option<&str> {
    let name = pair::opaque(library, id)?;
    let material = library.material(id)?;
    (PAINT.contains(&name)
        && material.flags.two_sided()
        && material.shader.eq_ignore_ascii_case("HardSurface"))
    .then_some(name)
}

fn painted(mesh: &Mesh, library: &MaterialLibrary) -> bool {
    PAINT.into_iter().all(|role| {
        mesh.submeshes
            .iter()
            .any(|range| range.index_count > 0 && paint(library, range.material_id) == Some(role))
    })
}

fn backing_slot(mesh: &Mesh, library: &MaterialLibrary) -> Option<u16> {
    let [range] = mesh.submeshes.as_slice() else {
        return None;
    };
    let material = library.material(range.material_id)?;
    (range.index_count > 0
        && pair::usable(mesh, library)
        && material.name.eq_ignore_ascii_case("internal_damage_pom")
        && material.shader.eq_ignore_ascii_case("Illum")
        && material.flags.two_sided()
        && pair::masked(material)
        && material.opacity >= material.alpha_test
        && !material.is_static_overlay(&library.path))
    .then_some(range.material_id)
}

impl Foredeck {
    /// Finds a continuous painted shell with all three backing nodes empty at LOD3.
    pub(super) fn find(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<Self> {
        if coarse.level != 3 {
            return None;
        }
        let joint = Pair::named(model, "Body_Front", "DM_Body_Front")?;
        let [root, _] = joint.nodes();
        let pairs = [
            joint,
            Pair::named(model, "Body", "DM_Body")?,
            Pair::named(model, "Front", "DM_Front")?,
        ];
        for section in pairs {
            let [outer, inner] = section.nodes();
            let shell = pair::mesh(coarse, outer)?;
            if (outer != root && model.nodes.get(outer)?.parent != Some(root))
                || pair::mesh(coarse, inner).is_some()
                || shell.origin()?.lod != coarse.level
                || !pair::usable(shell, library)
                || !painted(shell, library)
            {
                return None;
            }
        }
        Some(Self(pairs))
    }

    /// Selects complete LOD2 pairs only when all three sections recover their backing.
    pub(super) fn replacements(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        spare: usize,
    ) -> Option<BTreeSet<usize>> {
        if coarse.level != 3 || fine.level != 2 {
            return None;
        }
        let mut nodes: BTreeSet<_> = self
            .0
            .map(|section| {
                let [outer, _] = section.nodes();
                outer
            })
            .into();
        let shells = supports::cost(&nodes, model, coarse, fine, library)?;
        let mut remaining = spare.checked_sub(shells)?;
        let mut slot = None;
        for section in self.0 {
            let [outer, inner] = section.nodes();
            let current = pair::mesh(coarse, outer)?;
            let shell = pair::mesh(fine, outer)?;
            let lining = pair::mesh(fine, inner)?;
            remaining = remaining.checked_sub(lining.positions.len())?;
            let material = backing_slot(lining, library)?;
            if slot.replace(material).is_some_and(|id| id != material)
                || shell.origin()?.lod != fine.level
                || lining.origin()?.lod != fine.level
                || !painted(shell, library)
                || !backing::restored(
                    current,
                    shell,
                    lining,
                    &model.nodes.get(inner)?.transform,
                    |id| paint(library, id).is_some(),
                )?
            {
                return None;
            }
            nodes.insert(inner);
        }
        Some(nodes)
    }
}
