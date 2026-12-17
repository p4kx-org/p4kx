// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the Railen windshield and the hull that carries its upper frame.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::{hierarchy, pair};

const EXTERIOR: &str = "Objects/Spaceships/Ships/GAMA/railen/exterior/gama_railen_ext";
const GLASS: &str = "Glass_ext_ROO";

pub(super) fn missing(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<usize> {
    if !model.name.eq_ignore_ascii_case("gama_railen.cga")
        || !library.path.eq_ignore_ascii_case(EXTERIOR)
    {
        return None;
    }
    let body = hierarchy::unique(model, "body")?;
    let node = model.nodes.get(body)?;
    let shell = pair::mesh(coarse, body)?;
    if node.property("class") != Some("AnimatedJoint")
        || node.property("detach") != Some("False")
        || node.is_helper()
        || shell.origin()?.lod != coarse.level
        || !pair::usable(shell, library)
        || shell.submeshes.iter().any(|range| {
            library.material(range.material_id).is_some_and(|material| {
                material.is_glass() || material.name.eq_ignore_ascii_case(GLASS)
            })
        })
    {
        return None;
    }
    Some(body)
}

pub(super) fn glazed(shell: &Mesh, library: &MaterialLibrary) -> bool {
    has_pane(shell, library, GLASS)
}

pub(super) fn has_pane(shell: &Mesh, library: &MaterialLibrary, name: &str) -> bool {
    shell.submeshes.iter().any(|range| {
        range.index_count > 0
            && library.material(range.material_id).is_some_and(|material| {
                material.name.eq_ignore_ascii_case(name)
                    && material.is_glass()
                    && !material.hidden()
                    && material.opacity > 0.0
            })
    })
}

pub(super) fn restore(
    panels: BTreeSet<usize>,
    body: usize,
    fine: &Lod,
    library: &MaterialLibrary,
    mut include: impl FnMut(BTreeSet<usize>),
) {
    include(panels);
    // The simplified hull also omits the upper frame of the pane.
    if pair::mesh(fine, body).is_some_and(|mesh| glazed(mesh, library)) {
        include(BTreeSet::from([body]));
    }
}
