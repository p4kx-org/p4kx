// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Restores the front roof's inner face through the open lower bay.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::coverage::backing;
use super::hierarchy;
use super::pair::{self, Pair};

const LIBRARIES: [&str; 2] = [
    "objects/spaceships/ships/orig/600i/exterior/orig_600i_exterior",
    "objects/spaceships/ships/orig/600i/exterior/orig_600i_exec_edition.mtl",
];

pub(super) struct Roof(Pair);

fn metal(library: &MaterialLibrary, id: u16) -> bool {
    matches!(
        pair::opaque(library, id),
        Some("white_metal" | "dark_grey_metal" | "light_grey_metal" | "metal_bare")
    )
}

pub(super) fn complete(mesh: &Mesh, library: &MaterialLibrary) -> bool {
    const ROLES: [&str; 4] = [
        "tech_greeble",
        "damage_greeble",
        "heat_sheild",
        "white_metal",
    ];
    mesh.submeshes.len() == ROLES.len()
        && ROLES.iter().all(|role| {
            mesh.submeshes.iter().any(|range| {
                range.index_count > 0 && pair::opaque(library, range.material_id) == Some(*role)
            })
        })
}

impl Roof {
    pub(super) fn find(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<Self> {
        if !(1..=3).contains(&coarse.level)
            || !model.name.eq_ignore_ascii_case("ORIG_600i.cga")
            || !LIBRARIES
                .iter()
                .any(|name| library.path.eq_ignore_ascii_case(name))
        {
            return None;
        }
        let pair = Pair::named(model, "Front", "Front_2D_dmg")?;
        let [panel, inner] = pair.nodes();
        let nose = hierarchy::unique(model, "Nose")?;
        let shell = pair::mesh(coarse, panel)?;
        let bay = hierarchy::child(model, panel, "underpanel_front_a")?;
        let joint = model.nodes.get(panel)?;
        (joint.parent == Some(nose)
            && joint.property("class") == Some("AnimatedJoint")
            && shell.origin()?.lod == coarse.level
            && pair::usable(shell, library)
            && pair::mesh(coarse, bay).is_some()
            && pair::mesh(coarse, inner).is_none())
        .then_some(Self(pair))
    }

    pub(super) fn replacements(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        spare: usize,
    ) -> Option<BTreeSet<usize>> {
        let [panel, inner] = self.0.nodes();
        let lining = pair::mesh(fine, inner)?;
        let source = pair::mesh(fine, panel)?;
        let retained = pair::mesh(coarse, panel)?;
        if fine.level != 0
            || lining.positions.len() > spare
            || lining.origin()?.lod != fine.level
            || source.origin()?.lod != fine.level
            || !pair::usable(lining, library)
            || !pair::usable(source, library)
            || !complete(lining, library)
        {
            return None;
        }
        // Only the lining moves between levels. Check its clearance against the retained shell.
        backing::restored(
            source,
            retained,
            lining,
            &model.nodes.get(inner)?.transform,
            |id| metal(library, id),
        )?
        .then_some(BTreeSet::from([inner]))
    }
}
