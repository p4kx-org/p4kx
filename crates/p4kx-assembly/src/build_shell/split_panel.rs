// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks rigid panels whose painted shell and lining occupy the same surface.

use std::collections::BTreeSet;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::{hierarchy, pair};

pub(super) const NACELLES: [&str; 2] = ["Engine_FR_Split", "Engine_FL_Split"];
const PAINT: &str = "dark_grey_Paint";
const LINING: &str = "internal_pom";

pub(super) fn nacelles(model: &Model, coarse: &Lod) -> Option<BTreeSet<usize>> {
    NACELLES
        .into_iter()
        .map(|name| {
            let node = hierarchy::unique(model, name)?;
            (pair::mesh(coarse, node)?.origin()?.lod == coarse.level).then_some(node)
        })
        .collect()
}

pub(super) type Triangle = [[u32; 3]; 3];

pub(super) fn triangle(mesh: &Mesh, indices: [u32; 3]) -> Option<Triangle> {
    let point = |index: u32| {
        let p = mesh.positions.get(usize::try_from(index).ok()?)?;
        p.iter().all(|n| n.is_finite()).then(|| p.map(f32::to_bits))
    };
    let [a, b, c] = indices;
    let mut points = [point(a)?, point(b)?, point(c)?];
    points.sort_unstable();
    Some(points)
}

pub(super) fn triangles(
    mesh: &Mesh,
    library: &MaterialLibrary,
    name: &str,
) -> Option<BTreeSet<Triangle>> {
    let mut result = BTreeSet::new();
    for range in &mesh.submeshes {
        if pair::opaque(library, range.material_id) != Some(name) {
            continue;
        }
        let (faces, tail) = mesh.submesh_indices(range)?.as_chunks::<3>();
        if !tail.is_empty() {
            return None;
        }
        for &face in faces {
            let points = triangle(mesh, face)?;
            let [a, b, c] = points;
            if a != b && b != c {
                result.insert(points);
            }
        }
    }
    (!result.is_empty()).then_some(result)
}

pub(super) fn separates(
    coarse: &Mesh,
    fine: &Mesh,
    library: &MaterialLibrary,
    [paint, backing]: [&str; 2],
) -> bool {
    let coincident = |mesh: &Mesh| {
        let outer = triangles(mesh, library, paint)?;
        let inner = triangles(mesh, library, backing)?;
        Some(!outer.is_disjoint(&inner))
    };
    coincident(coarse) == Some(true) && coincident(fine) == Some(false)
}

pub(super) fn separated(coarse: &Mesh, fine: &Mesh, library: &MaterialLibrary) -> bool {
    separates(coarse, fine, library, [PAINT, LINING])
}

/// A border can move between the two mirrored meshes when their surfaces are simplified.
pub(super) fn cost(
    nodes: &BTreeSet<usize>,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
) -> Option<usize> {
    let mut before = BTreeSet::new();
    let mut after = BTreeSet::new();
    let mut extra = 0_usize;
    for &node in nodes {
        let current = pair::mesh(coarse, node)?;
        let replacement = pair::mesh(fine, node)?;
        if !pair::usable(current, library)
            || !pair::usable(replacement, library)
            || !separated(current, replacement, library)
        {
            return None;
        }
        before.extend(current.submeshes.iter().map(|sub| sub.material_id));
        after.extend(replacement.submeshes.iter().map(|sub| sub.material_id));
        extra = extra.checked_add(
            replacement
                .positions
                .len()
                .checked_sub(current.positions.len())?,
        )?;
    }
    before.is_subset(&after).then_some(extra)
}
