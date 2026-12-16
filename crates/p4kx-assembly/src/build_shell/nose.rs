// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks whether the simplified bow exposes its internal structure through the cladding.

use p4kx_model::{Lod, MaterialLibrary, Model};

use super::{coverage, hierarchy, pair};

const EXTERIOR: &str = "objects/spaceships/ships/misc/hull_a/misc_hull_a";
const PANEL: &str = "HS_Panel_Paint_Primary_A";
const FRAME: &str = "Damage_Internal_Structure";

pub(super) struct Nose(usize);

impl Nose {
    pub(super) fn find(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<Self> {
        if !model.name.eq_ignore_ascii_case("MISC_Hull_A.cga")
            || !library.path.eq_ignore_ascii_case(EXTERIOR)
        {
            return None;
        }
        let body = hierarchy::unique(model, "body")?;
        let node = hierarchy::child(model, body, "nose")?;
        let mesh = pair::mesh(coarse, node)?;
        if model.nodes.get(node)?.is_helper()
            || mesh.origin()?.lod != coarse.level
            || !pair::usable(mesh, library)
        {
            return None;
        }
        [PANEL, FRAME]
            .into_iter()
            .all(|role| {
                mesh.submeshes.iter().any(|range| {
                    range.index_count > 0 && pair::two_sided(library, range.material_id, role)
                })
            })
            .then_some(Self(node))
    }

    pub(super) fn restored(
        self,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
    ) -> Option<usize> {
        let current = pair::mesh(coarse, self.0)?;
        let original = pair::mesh(fine, self.0)?;
        coverage::side::restored(
            current,
            original,
            |id| pair::two_sided(library, id, PANEL),
            |id| pair::two_sided(library, id, FRAME),
        )
        .then_some(self.0)
    }
}
