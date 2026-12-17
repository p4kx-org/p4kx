// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Keeps the hull and paired engine recesses of the Blue and Red independently.

use p4kx_model::{Lod, MaterialLibrary, Model};

use crate::build_shell::coverage::compound::Section;
use crate::build_shell::coverage::recess;
use crate::build_shell::{hierarchy, hole, pair, panels};

const BLUE: &str = "Objects/Spaceships/Ships/DRAK/Cutlass/Cutlass_Blue/DRAK_Cutlass_Blue.mtl";

pub(super) fn has_pipes(model: &Model, library: &MaterialLibrary) -> bool {
    hole::is_cutlass_red(model, library)
        || (model.name.eq_ignore_ascii_case("DRAK_Cutlass_Blue.cga")
            && library.path.eq_ignore_ascii_case(BLUE))
}

pub(super) fn pipes(section: &Section<'_>, library: &MaterialLibrary) -> bool {
    !super::present(section.coarse, library, "pipes")
        && section.fine.submeshes.iter().any(|range| {
            let id = range.material_id;
            range.index_count > 0
                && pair::two_sided(library, id, "pipes")
                && library.material(id).is_some_and(|m| m.shader == "Illum")
        })
        && [section.coarse, section.fine].into_iter().all(|mesh| {
            super::present(mesh, library, "engine") && super::present(mesh, library, "Metal_A")
        })
}

pub(super) fn body(
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
    spare: usize,
) -> Option<(usize, usize)> {
    let red = hole::is_cutlass_red(model, library);
    let body = if red {
        hole::missing(model, coarse, library)?
    } else {
        let root = hierarchy::unique(model, "DRAK_Cutlass_Blue")?;
        hierarchy::child(model, root, "Body")?
    };
    let section = |node| panels::section(model, node, coarse, fine, library);
    let hull = section(body)?;
    let cost = hull.extra_vertices()?;
    if cost > spare {
        return None;
    }
    let restored = if red {
        hole::repaired(&hull, library)?
    } else {
        let tail = section(hierarchy::child(model, body, "Tail")?)?;
        recess::uncovered(
            &hull,
            &tail,
            recess::Lining::Retained,
            |id| pair::two_sided(library, id, "Paint_Black"),
            |id| pair::two_sided(library, id, "internal_pom"),
        )?
    };
    restored.then_some((body, cost))
}
