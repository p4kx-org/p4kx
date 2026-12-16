// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Tests crossings between rigid exterior surfaces in model space.

use p4kx_model::{MaterialLibrary, Mesh, Model};

use crate::world_box::{WorldBox, node_chain, transform_point};

type Point = [f32; 3];
type Triangle = [Point; 3];

fn overlaps(a: WorldBox, b: WorldBox) -> bool {
    let before = |low: Point, high: Point| low.into_iter().zip(high).all(|(l, h)| l <= h);
    before(a.min(), b.max()) && before(b.min(), a.max())
}

// The sign of the tetrahedron volume locates a point relative to the face.
fn side(face: Triangle, [px, py, pz]: Point) -> f64 {
    let [[ax, ay, az], [bx, by, bz], [cx, cy, cz]] = face.map(|[x, y, z]| {
        [
            f64::from(x) - f64::from(px),
            f64::from(y) - f64::from(py),
            f64::from(z) - f64::from(pz),
        ]
    });
    let nx = by.mul_add(cz, -bz * cy);
    let ny = bz.mul_add(cx, -bx * cz);
    let nz = bx.mul_add(cy, -by * cx);
    ax.mul_add(nx, ay.mul_add(ny, az * nz))
}

fn crosses(face: Triangle, [a, b, c]: Triangle) -> bool {
    let [first, second, third] = face;
    let [sa, sb, sc] = [a, b, c].map(|point| side(face, point));
    [(a, b, sa, sb), (b, c, sb, sc), (c, a, sc, sa)]
        .into_iter()
        .any(|(start, end, s, t)| {
            if s * t >= 0.0 {
                return false;
            }
            let edges = [(first, second), (second, third), (third, first)]
                .map(|(x, y)| side([start, end, x], y));
            edges.iter().all(|&d| d >= 0.0) || edges.iter().all(|&d| d <= 0.0)
        })
}

pub(super) struct Surface {
    bounds: WorldBox,
    faces: Vec<(WorldBox, Triangle)>,
}

impl Surface {
    pub(super) fn read(model: &Model, mesh: &Mesh, library: &MaterialLibrary) -> Option<Self> {
        let world = node_chain(model, mesh.node)?;
        let point = |index: u32| {
            let local = mesh.positions.get(usize::try_from(index).ok()?)?;
            let position = transform_point(&world, *local);
            position.iter().all(|v| v.is_finite()).then_some(position)
        };
        let mut bounds = None;
        let mut faces = Vec::new();
        for range in &mesh.submeshes {
            // Metal trim can join the two surfaces even when its shader blends.
            let material = library.material(range.material_id)?;
            if material.hidden() || material.is_static_overlay(&library.path) {
                continue;
            }
            let (triangles, tail) = mesh.submesh_indices(range)?.as_chunks::<3>();
            if !tail.is_empty() {
                return None;
            }
            for &[a, b, c] in triangles {
                let triangle = [point(a)?, point(b)?, point(c)?];
                let area = WorldBox::around(triangle)?;
                WorldBox::grow_with_box(&mut bounds, &area);
                faces.push((area, triangle));
            }
        }
        faces.sort_unstable_by(|(left, _), (right, _)| left.min()[1].total_cmp(&right.min()[1]));
        Some(Self {
            bounds: bounds?,
            faces,
        })
    }

    pub(super) fn intersects(&self, other: &Self) -> bool {
        if !overlaps(self.bounds, other.bounds) {
            return false;
        }
        // Sweep along the hull, skipping whole rows of faces outside the joint.
        let mut candidates = other.faces.as_slice();
        self.faces.iter().any(|&(area, a)| {
            if !overlaps(other.bounds, area) {
                return false;
            }
            while let Some(((bounds, _), rest)) = candidates.split_first() {
                if bounds.max()[1] >= area.min()[1] {
                    break;
                }
                candidates = rest;
            }
            candidates
                .iter()
                .take_while(|(bounds, _)| bounds.min()[1] <= area.max()[1])
                .any(|&(bounds, b)| overlaps(area, bounds) && (crosses(a, b) || crosses(b, a)))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossing_requires_a_cut_through_the_face() {
        let plate = [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]];
        let arm = [[0.2, 0.2, -1.], [0.2, 0.2, 1.], [0.3, 0.2, 1.]];
        assert!(crosses(plate, arm));
        assert!(crosses(plate, [arm[2], arm[1], arm[0]]));
        assert!(!crosses(plate, arm.map(|[x, y, z]| [x + 0.7, y, z])));
        assert!(!crosses(plate, arm.map(|[x, y, z]| [x, y, z + 2.])));
        assert!(!crosses(plate, plate));
        assert!(!crosses([plate[0]; 3], arm));
    }
}
