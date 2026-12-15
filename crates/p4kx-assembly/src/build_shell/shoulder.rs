// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Identifies the lined shoulder panel on the right of the Shiv.

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::{coverage, hierarchy, pair};

const EXTERIOR: &str = "objects/spaceships/ships/glsn/shiv/maelstrom/glsn_shiv";

pub(super) struct Shoulder {
    node: usize,
    paint: u16,
    lining: u16,
}

fn slot(mesh: &Mesh, library: &MaterialLibrary, role: &str) -> Option<u16> {
    let mut ids = mesh.submeshes.iter().filter_map(|sub| {
        (sub.index_count > 0 && pair::opaque(library, sub.material_id) == Some(role))
            .then_some(sub.material_id)
    });
    let id = ids.next()?;
    ids.all(|other| other == id).then_some(id)
}

impl Shoulder {
    pub(super) fn find(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<Self> {
        if !model.name.eq_ignore_ascii_case("GLSN_Shiv.cga")
            || !library.path.eq_ignore_ascii_case(EXTERIOR)
        {
            return None;
        }
        let body = hierarchy::unique(model, "Body")?;
        let node = hierarchy::child(model, body, "dbr_Body_Right_addon")?;
        let panel = model.nodes.get(node)?;
        let mesh = pair::mesh(coarse, node)?;
        if panel.is_helper()
            || panel.property("class") != Some("AnimatedJoint")
            || panel.property("detach") != Some("True")
            || mesh.origin()?.lod != coarse.level
            || !pair::usable(mesh, library)
        {
            return None;
        }
        let paint = slot(mesh, library, "alternate_panel_color")?;
        let lining = slot(mesh, library, "internal_pom")?;
        if library.material(paint)?.flags.two_sided()
            || !library.material(lining)?.flags.two_sided()
        {
            return None;
        }
        Some(Self {
            node,
            paint,
            lining,
        })
    }

    pub(super) fn replacement(
        &self,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        spare: usize,
    ) -> Option<usize> {
        let current = pair::mesh(coarse, self.node)?;
        let original = pair::mesh(fine, self.node)?;
        let extra = original
            .positions
            .len()
            .checked_sub(current.positions.len())?;
        (fine.level == 1
            && extra <= spare
            && pair::intact(current, original, library)
            && pair::intact(original, current, library)
            && coverage::lined(current, original, self.paint, self.lining))
        .then_some(self.node)
    }
}
