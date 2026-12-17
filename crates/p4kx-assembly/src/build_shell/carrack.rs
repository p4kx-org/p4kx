// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Verifies the Carrack's asymmetric wing paint and the paired stripes on its stern.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::coverage::compound::Outside;
use super::coverage::finish::{self, Area, DepthChange};
use super::{hierarchy, pair, panels};

const EXTERIOR: &str = "objects/spaceships/ships/anvl/carrack/exterior/anvl_carrack_ext";
const SECONDARY: &str = "EXT_paint_tileable_secondary_A";
const DARK: &str = "EXT_paint_tileable_dark_A";

pub(super) struct Carrack {
    right: usize,
    left: usize,
}

fn joint(model: &Model, pivot: &str, name: &str) -> Option<usize> {
    let parent = hierarchy::unique(model, pivot)?;
    let node = hierarchy::child(model, parent, name)?;
    let joint = model.nodes.get(node)?;
    (joint.property("class") == Some("AnimatedJoint") && joint.property("detach") == Some("False"))
        .then_some(node)
}

fn indices(mesh: &Mesh, library: &MaterialLibrary, finish: &str) -> usize {
    mesh.submeshes
        .iter()
        .filter(|s| pair::two_sided(library, s.material_id, finish))
        .map(|s| s.index_count)
        .sum()
}

fn stern(
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
    spare: usize,
) -> Option<usize> {
    const STRIPE: &str = "EXT_paint_lf_dark_B";
    let rear = joint(model, "middle", "rear")?;
    let panel = panels::section(model, rear, coarse, fine, library)?;
    if panel.extra_vertices()? > spare
        || indices(panel.coarse, library, STRIPE) >= indices(panel.fine, library, STRIPE)
    {
        return None;
    }
    finish::mirrored(
        &panel,
        DepthChange::FlushUpperStrip,
        |id| pair::two_sided(library, id, "EXT_paint_lf_primary_B"),
        |id| pair::two_sided(library, id, STRIPE),
        |id| pair::opaque(library, id).is_some(),
    )?
    .then_some(rear)
}

impl Carrack {
    pub(super) fn find(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<Self> {
        if coarse.level != 3
            || !model.name.eq_ignore_ascii_case("ANVL_Carrack.cga")
            || !library.path.eq_ignore_ascii_case(EXTERIOR)
        {
            return None;
        }
        let right = joint(model, "Wing_Rotation_Y_Stance_R", "Wings_R")?;
        let left = joint(model, "Wing_Rotation_Y_Stance_L", "Wings_L")?;
        let starboard = pair::mesh(coarse, right)?;
        let port = pair::mesh(coarse, left)?;
        let patch = indices(starboard, library, SECONDARY);
        if patch == 0
            || indices(port, library, SECONDARY) != 0
            || indices(starboard, library, DARK).checked_add(patch)? != indices(port, library, DARK)
        {
            return None;
        }
        Some(Self { right, left })
    }

    pub(super) fn replacements(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        spare: usize,
    ) -> Option<BTreeSet<usize>> {
        let secondary = |id| pair::two_sided(library, id, SECONDARY);
        let dark = |id| pair::two_sided(library, id, DARK);
        let right =
            panels::checked_section(model, self.right, coarse, fine, library, |old, new| {
                secondary(old) && dark(new)
            })?;
        let left = panels::section(model, self.left, coarse, fine, library)?;
        let remaining = spare.checked_sub(right.extra_vertices()?)?;
        if indices(right.fine, library, SECONDARY) != 0
            || indices(left.fine, library, SECONDARY) != 0
        {
            return None;
        }
        if !finish::reflected(
            &right,
            &left,
            Area::RightPanel(Outside::Lower),
            secondary,
            dark,
            |id| pair::opaque(library, id).is_some(),
        )? {
            return None;
        }
        let mut selected = BTreeSet::from([self.right]);
        if let Some(rear) = stern(model, coarse, fine, library, remaining) {
            selected.insert(rear);
        }
        Some(selected)
    }
}
