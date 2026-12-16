// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the central spoiler and the connected shell panels for protruding interior layers.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::pair::{self, Pair};
use super::{coverage::compound, supports};
use crate::world_box;

pub(super) struct Stern(Pair);

fn exterior(library: &MaterialLibrary, id: u16) -> bool {
    pair::opaque(library, id).is_some_and(|name| {
        ["metal_painted_dark", "metal_painted_dark2", "metal_bare_b"]
            .iter()
            .any(|role| name.eq_ignore_ascii_case(role))
    })
}

fn lining(library: &MaterialLibrary, id: u16) -> bool {
    pair::opaque(library, id).is_some_and(|name| {
        name.eq_ignore_ascii_case("internal_pom") || name.eq_ignore_ascii_case("internal_structure")
    })
}

fn has_lining(mesh: &Mesh, library: &MaterialLibrary) -> bool {
    mesh.submeshes.iter().any(|range| {
        range.index_count > 0 && pair::two_sided(library, range.material_id, "internal_pom")
    })
}

fn lined(mesh: &Mesh, library: &MaterialLibrary) -> bool {
    has_lining(mesh, library)
        && mesh
            .submeshes
            .iter()
            .all(|range| lining(library, range.material_id))
}

fn section(
    model: &Model,
    coarse: &Lod,
    library: &MaterialLibrary,
    parent: &str,
    insert: &str,
) -> Option<Pair> {
    let pair = Pair::named(model, parent, insert)?;
    let [shell, inner] = pair.nodes();
    let cover = pair::mesh(coarse, shell)?;
    let backing = pair::mesh(coarse, inner)?;
    (cover.origin()?.lod == coarse.level
        && backing.origin()?.lod == coarse.level
        && cover
            .submeshes
            .iter()
            .any(|s| exterior(library, s.material_id))
        && has_lining(backing, library))
    .then_some(pair)
}

fn panels(
    model: &Model,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
    spare: usize,
) -> Option<BTreeSet<usize>> {
    let mut nodes = BTreeSet::new();
    for (parent, insert) in [
        ("body", "body_guts"),
        ("nose", "nose_guts"),
        ("body_nose_connect", "body_nose_connect_guts"),
        ("leg_left", "leg_left_guts"),
        ("leg_right", "leg_right_guts"),
        ("wing_back_left", "wing_back_left_guts_01"),
        ("wing_back_left", "wing_back_left_guts_02"),
        ("wing_back_right", "wing_back_right_guts_01"),
        ("wing_back_right", "wing_back_right_guts_02"),
        ("spoiler_mid", "spoiler_mid_guts"),
    ] {
        nodes.extend(section(model, coarse, library, parent, insert)?.nodes());
    }
    if supports::cost(&nodes, model, coarse, fine, library)? > spare {
        return None;
    }
    let sections = nodes
        .iter()
        .map(|&id| {
            Some(compound::Section {
                coarse: pair::mesh(coarse, id)?,
                fine: pair::mesh(fine, id)?,
                frame: world_box::node_chain(model, id)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let metal = |id| {
        exterior(library, id)
            || matches!(
                pair::opaque(library, id),
                Some("metal_bare_a" | "metal_bare_a_dupe")
            )
    };
    let recovered = compound::restored(&sections, metal, |id| lining(library, id))?;
    recovered.then_some(nodes)
}

impl Stern {
    pub(super) fn find(model: &Model, coarse: &Lod, library: &MaterialLibrary) -> Option<Self> {
        let pair = section(model, coarse, library, "spoiler_mid", "spoiler_mid_guts")?;
        let [_, inner] = pair.nodes();
        (coarse.level == 3 && lined(pair::mesh(coarse, inner)?, library)).then_some(Self(pair))
    }

    pub(super) fn replacements(
        self,
        model: &Model,
        coarse: &Lod,
        fine: &Lod,
        library: &MaterialLibrary,
        spare: usize,
    ) -> Option<BTreeSet<usize>> {
        let [_, inner] = self.0.nodes();
        if fine.level != 2 || !lined(pair::mesh(fine, inner)?, library) {
            return None;
        }
        let cost = self
            .0
            .covered_cost(model, coarse, fine, library, exterior, lining)?;
        panels(model, coarse, fine, library, spare)
            .or_else(|| (cost <= spare).then(|| self.0.nodes().into()))
    }
}
