// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the supports of the cargo and cabin steps on both sides of the MPUV.

use std::ops::RangeInclusive;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::{hierarchy, pair};

const CARGO_NODE: &str = "Cargo_Container_Exterior";
const MPUV: &str = "objects/spaceships/ships/argo/mpuv_utility_vehicle/MPUV";
const TRANSPORT: &str = "objects/spaceships/ships/argo/mpuv_utility_vehicle/mpuv_transport.mtl";
const DARK_METAL: &str = "metal_ext_dark";

// Node-local metres. Each plate projects beyond both brackets.
struct Layout {
    rim_x: f32,
    plate_top_z: f32,
    inner_x: f32,
    bracket_y: [RangeInclusive<f32>; 2],
    gap_z: f32,
}

const CARGO: Layout = Layout {
    rim_x: 2.2,
    plate_top_z: -1.18,
    inner_x: 1.7,
    bracket_y: [0.22..=0.48, 1.24..=1.5],
    gap_z: -1.12,
};

const CABIN: Layout = Layout {
    rim_x: 1.15,
    plate_top_z: -1.1,
    inner_x: 0.68,
    bracket_y: [0.10..=0.25, 0.75..=0.91],
    gap_z: -0.96,
};

#[derive(Default)]
struct Side {
    aft_rim: bool,
    front_rim: bool,
    crossings: [usize; 2],
}

impl Side {
    fn observe(&mut self, triangle: [[f32; 3]; 3], sign: f32, layout: &Layout) {
        for [x, y, z] in triangle {
            if x * sign > layout.rim_x && z < layout.plate_top_z {
                self.aft_rim |= y < *layout.bracket_y[0].start();
                self.front_rim |= y > *layout.bracket_y[1].end();
            }
        }
        if triangle.iter().all(|[x, _, _]| x * sign > layout.inner_x)
            && triangle.iter().any(|[_, _, z]| *z < layout.gap_z)
            && triangle.iter().any(|[_, _, z]| *z > layout.gap_z)
        {
            for (slot, count) in layout.bracket_y.iter().zip(&mut self.crossings) {
                if triangle.iter().all(|[_, y, _]| slot.contains(y)) {
                    *count += 1;
                }
            }
        }
    }

    const fn has_plate(&self) -> bool {
        self.aft_rim && self.front_rim
    }

    fn matches(&self, crossings: usize) -> bool {
        self.has_plate() && self.crossings == [crossings; 2]
    }

    fn supported(&self) -> bool {
        self.has_plate() && self.crossings.iter().all(|&count| count > 0)
    }
}

fn measure(
    mesh: &Mesh,
    library: &MaterialLibrary,
    material: &str,
    layout: &Layout,
) -> Option<([Side; 2], usize)> {
    if !pair::usable(mesh, library) {
        return None;
    }
    let mut metal = mesh.submeshes.iter().filter(|sub| {
        pair::opaque(library, sub.material_id)
            .is_some_and(|name| name.eq_ignore_ascii_case(material))
    });
    let (triangles, trailing) = mesh.submesh_indices(metal.next()?)?.as_chunks::<3>();
    if metal.next().is_some() || !trailing.is_empty() {
        return None;
    }
    let mut left = Side::default();
    let mut right = Side::default();
    let vertex = |index: u32| mesh.positions.get(index as usize).copied();
    for &[a, b, c] in triangles {
        let points = [vertex(a)?, vertex(b)?, vertex(c)?];
        left.observe(points, -1.0, layout);
        right.observe(points, 1.0, layout);
    }
    Some(([left, right], triangles.len()))
}

fn matches(mesh: &Mesh, level: u32, library: &MaterialLibrary) -> Option<()> {
    let (sides, count) = measure(mesh, library, DARK_METAL, &CARGO)?;
    let crossings = match (level, count) {
        (0, 3570) => 31,
        (1, 1793) | (2, 821) | (3, 422) => 0,
        _ => return None,
    };
    sides
        .iter()
        .all(|side| side.matches(crossings))
        .then_some(())
}

pub(super) fn cargo(model: &Model, level: &Lod, library: &MaterialLibrary) -> Option<usize> {
    if !model.name.eq_ignore_ascii_case("ARGO_MPUV.cga") || !library.path.eq_ignore_ascii_case(MPUV)
    {
        return None;
    }
    let node = hierarchy::unique(model, CARGO_NODE)?;
    matches(pair::mesh(level, node)?, level.level, library)?;
    Some(node)
}

pub(super) fn cargo_cost(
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

fn cabin_metal(library: &MaterialLibrary) -> Option<&'static str> {
    if library.path.eq_ignore_ascii_case(MPUV) {
        Some(DARK_METAL)
    } else if library.path.eq_ignore_ascii_case(TRANSPORT) {
        Some("metal_exterior_black")
    } else {
        None
    }
}

pub(super) fn cabin(model: &Model, level: &Lod, library: &MaterialLibrary) -> Option<usize> {
    let name = if model.name.eq_ignore_ascii_case("ARGO_MPUV_1T.cga") {
        "nose_steps"
    } else if model.name.eq_ignore_ascii_case("ARGO_MPUV.cga")
        || model.name.eq_ignore_ascii_case("ARGO_MPUV_Transport.cga")
    {
        "Nose"
    } else {
        return None;
    };
    let node = hierarchy::unique(model, name)?;
    let mesh = pair::mesh(level, node)?;
    if model.nodes.get(node)?.is_helper() || mesh.origin()?.lod != level.level {
        return None;
    }
    let (sides, _) = measure(mesh, library, cabin_metal(library)?, &CABIN)?;
    sides.iter().all(|side| side.matches(0)).then_some(node)
}

pub(super) fn supported(mesh: &Mesh, library: &MaterialLibrary) -> bool {
    cabin_metal(library)
        .and_then(|metal| measure(mesh, library, metal, &CABIN))
        .is_some_and(|(sides, _)| sides.iter().all(Side::supported))
}

#[cfg(test)]
#[path = "steps_tests.rs"]
mod tests;
