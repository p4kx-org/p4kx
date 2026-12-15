// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Keeps the cargo step attached when simplification omits its support brackets.

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::pair;

const CARGO_NODE: &str = "Cargo_Container_Exterior";

// Container-local metres. Each plate projects beyond both brackets.
const PLATE_RIM_X: f32 = 2.2;
const PLATE_TOP_Z: f32 = -1.18;
const BRACKET_INNER_X: f32 = 1.7;
const BRACKET_Y: [std::ops::RangeInclusive<f32>; 2] = [0.22..=0.48, 1.24..=1.5];
const GAP_PLANE_Z: f32 = -1.12;

#[derive(Default)]
struct Side {
    aft_rim: bool,
    front_rim: bool,
    crossings: [usize; 2],
}

impl Side {
    fn observe(&mut self, triangle: [[f32; 3]; 3], sign: f32) {
        for [x, y, z] in triangle {
            if x * sign > PLATE_RIM_X && z < PLATE_TOP_Z {
                self.aft_rim |= y < *BRACKET_Y[0].start();
                self.front_rim |= y > *BRACKET_Y[1].end();
            }
        }
        if triangle.iter().all(|[x, _, _]| x * sign > BRACKET_INNER_X)
            && triangle.iter().any(|[_, _, z]| *z < GAP_PLANE_Z)
            && triangle.iter().any(|[_, _, z]| *z > GAP_PLANE_Z)
        {
            for (slot, count) in BRACKET_Y.iter().zip(&mut self.crossings) {
                if triangle.iter().all(|[_, y, _]| slot.contains(y)) {
                    *count += 1;
                }
            }
        }
    }

    fn matches(&self, crossings: usize) -> bool {
        self.aft_rim && self.front_rim && self.crossings == [crossings; 2]
    }
}

// The step shares its mesh and material with the container. Only LOD0 has
// triangles crossing the gap between each plate and its two mounts.
fn matches(mesh: &Mesh, level: u32, library: &MaterialLibrary) -> Option<()> {
    if !pair::usable(mesh, library) {
        return None;
    }
    let mut metal = mesh.submeshes.iter().filter(|sub| {
        pair::opaque(library, sub.material_id)
            .is_some_and(|name| name.eq_ignore_ascii_case("metal_ext_dark"))
    });
    let (triangles, trailing) = mesh.submesh_indices(metal.next()?)?.as_chunks::<3>();
    if metal.next().is_some() || !trailing.is_empty() {
        return None;
    }
    let crossings = match (level, triangles.len()) {
        (0, 3570) => 31,
        (1, 1793) | (2, 821) | (3, 422) => 0,
        _ => return None,
    };
    let mut left = Side::default();
    let mut right = Side::default();
    let vertex = |index: u32| mesh.positions.get(index as usize).copied();
    for &[a, b, c] in triangles {
        let points = [vertex(a)?, vertex(b)?, vertex(c)?];
        left.observe(points, -1.0);
        right.observe(points, 1.0);
    }
    (left.matches(crossings) && right.matches(crossings)).then_some(())
}

pub(super) fn find(model: &Model, level: &Lod, library: &MaterialLibrary) -> Option<usize> {
    if !model.name.eq_ignore_ascii_case("ARGO_MPUV.cga")
        || !library
            .path
            .eq_ignore_ascii_case("objects/spaceships/ships/argo/mpuv_utility_vehicle/MPUV")
    {
        return None;
    }
    let node = model
        .nodes
        .iter()
        .position(|node| node.name == CARGO_NODE)?;
    matches(pair::mesh(level, node)?, level.level, library)?;
    Some(node)
}

pub(super) fn cost(
    node: usize,
    coarse: &Lod,
    fine: &Lod,
    library: &MaterialLibrary,
) -> Option<usize> {
    let current = pair::mesh(coarse, node)?;
    let replacement = pair::mesh(fine, node)?;
    if fine.level != 0 {
        return None;
    }
    matches(replacement, fine.level, library)?;
    Some(
        replacement
            .positions
            .len()
            .saturating_sub(current.positions.len()),
    )
}

#[cfg(test)]
#[path = "cargo_step_tests.rs"]
mod tests;
