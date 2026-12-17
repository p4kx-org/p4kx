// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Matches the 85X cockpit lining and the finish along the port stern.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::{coverage, hierarchy, pair, panels, supports, windscreen};

const EXTERIOR: &str = "Objects/Spaceships/Ships/ORIG/85X/ORIG_85x";
const LINING: &str = "internals_POM";
const TRIM: &str = "interior_gubs";

pub(super) struct Cabin {
    body: usize,
    lining: usize,
}

pub(super) fn missing(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<Cabin> {
    if !model.name.eq_ignore_ascii_case("ORIG_85x.cga")
        || !library.path.eq_ignore_ascii_case(EXTERIOR)
    {
        return None;
    }
    let body = hierarchy::unique(model, "Body")?;
    let lining = hierarchy::child(model, body, "Body_internals")?;
    let canopy = hierarchy::child(model, body, "Canopy")?;
    let node = model.nodes.get(body)?;
    if node.property("class") != Some("Animated")
        || node.property("detach") != Some("False")
        || node.is_helper()
        || model.nodes.get(lining)?.is_helper()
        || model.nodes.get(canopy)?.is_helper()
        || pair::mesh(coarse, lining).is_some()
    {
        return None;
    }
    let glass = pair::mesh(coarse, canopy)?;
    for mesh in [pair::mesh(coarse, body)?, glass] {
        if mesh.origin()?.lod != coarse.level
            || !pair::usable(mesh, library)
            || mesh.submeshes.iter().any(|range| {
                library.material(range.material_id).is_some_and(|material| {
                    material.name.eq_ignore_ascii_case(LINING)
                        || material.name.eq_ignore_ascii_case(TRIM)
                })
            })
        {
            return None;
        }
    }
    ["glass", "glass_interior"]
        .iter()
        .all(|name| windscreen::has_pane(glass, library, name))
        .then_some(Cabin { body, lining })
}

pub(super) fn complete(mesh: &Mesh, library: &MaterialLibrary) -> bool {
    let mut lining = false;
    let mut trim = false;
    for range in &mesh.submeshes {
        if range.index_count == 0 {
            continue;
        }
        let Some(material) = library.material(range.material_id) else {
            return false;
        };
        if material.name.eq_ignore_ascii_case(LINING) {
            lining |= pair::opaque(library, range.material_id).is_some();
        } else if material.name.eq_ignore_ascii_case(TRIM) {
            trim |= pair::masked(material);
        }
    }
    lining && trim
}

impl Cabin {
    pub(super) fn replacements(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        spare: usize,
    ) -> Option<BTreeSet<usize>> {
        let lining = pair::mesh(fine, self.lining)?;
        if !complete(lining, library) {
            return None;
        }
        let mut selected = BTreeSet::from([self.lining]);
        let remaining =
            spare.checked_sub(supports::cost(&selected, model, coarse, fine, library)?)?;
        if let Some(shell) = panels::section(model, self.body, coarse, fine, library)
            && shell.fine.origin() == lining.origin()
            && shell.extra_vertices().is_some_and(|cost| cost <= remaining)
            && coverage::finish::port_stern(
                &shell,
                |id| pair::two_sided(library, id, "Grey"),
                |id| pair::two_sided(library, id, "Dark"),
                |id| pair::opaque(library, id).is_some(),
            ) == Some(true)
        {
            selected.insert(self.body);
        }
        Some(selected)
    }
}
