// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Rigid alignment against an independently placed, mirrored mesh in the same LOD.

mod reference;

use super::{Bounds, Mesh, NmcFrames, Transform, cross, dot, is_proper_rigid, point};
use crate::vector::normalise;

type Point = [f32; 3];
type Sample = ([u32; 2], Point);
// Shared positions in separately quantised vertex streams can differ by one millimetre.
const VERTEX_EPSILON: f32 = 0.001;
const MIRRORS: [Point; 3] = [[-1., 1., 1.], [1., -1., 1.], [1., 1., -1.]];

pub(super) fn correction(
    frames: NmcFrames<'_>,
    meshes: &[Mesh],
    mesh: &Mesh,
    target: &Bounds,
) -> Option<Transform> {
    let source = frames.frame(mesh.node)?;
    let mut references = meshes.iter().filter_map(|other| {
        if other.node == mesh.node
            || mesh.submeshes.is_empty()
            || !mesh
                .submeshes
                .iter()
                .map(|sub| sub.material_id)
                .eq(other.submeshes.iter().map(|sub| sub.material_id))
        {
            return None;
        }
        let frame = frames.frame(other.node)?;
        if frame.geometry_type() != source.geometry_type() {
            return None;
        }
        let reference = Bounds::authored(frame, other)?;
        if other.indices == mesh.indices && other.positions.len() == mesh.positions.len() {
            if mesh.submeshes.len() != 1 || target.matches_faces(&reference) {
                return None;
            }
            let mut candidates = MIRRORS
                .into_iter()
                .filter(|&axis| target.matches_faces(&reflected(&reference, axis)));
            let axis = candidates.next()?;
            if candidates.next().is_some()
                || !reference.matches_faces(&bounds(other, Transform::IDENTITY))
            {
                return None;
            }
            return Some((other, Evidence::IdenticalTopology(axis)));
        }
        let relation = reference::relation(
            source,
            frame,
            target,
            &reference,
            other.indices.len() == mesh.indices.len(),
        )?;
        Some((other, Evidence::IndependentUv(relation)))
    });
    let (other, evidence) = references.next()?;
    if references.next().is_some() {
        return None;
    }
    align_reference(mesh, other, evidence, target)
}

fn align_reference(
    mesh: &Mesh,
    other: &Mesh,
    evidence: Evidence,
    target: &Bounds,
) -> Option<Transform> {
    let samples = sorted(mesh)?;
    let peer = sorted(other)?;
    match evidence {
        Evidence::IdenticalTopology(axis) => {
            let pairs: Vec<_> = samples
                .into_iter()
                .zip(peer)
                .map(|((uv, p), (other_uv, q))| (uv == other_uv).then_some((p, mirror(q, axis))))
                .collect::<Option<_>>()?;
            let transform = alignment(&pairs, VERTEX_EPSILON)?;
            target
                .matches_faces(&bounds(mesh, transform))
                .then_some(transform)
        }
        Evidence::IndependentUv(relation) => {
            reference::correction(&samples, &peer, &relation, target)
        }
    }
}

enum Evidence {
    IdenticalTopology(Point),
    IndependentUv(reference::Relation),
}

fn bounds(mesh: &Mesh, transform: Transform) -> Bounds {
    let mut result = Bounds::EMPTY;
    for &vertex in &mesh.positions {
        result.include(point(transform, vertex));
    }
    result
}

fn reflected(bounds: &Bounds, axis: Point) -> Bounds {
    let mut result = Bounds::EMPTY;
    result.include(mirror(bounds.min, axis));
    result.include(mirror(bounds.max, axis));
    result
}

fn mirror([x, y, z]: Point, [sx, sy, sz]: Point) -> Point {
    [x * sx, y * sy, z * sz]
}

fn subtract([x, y, z]: Point, [dx, dy, dz]: Point) -> Point {
    [x - dx, y - dy, z - dz]
}

fn sorted(mesh: &Mesh) -> Option<Vec<Sample>> {
    if mesh.uvs.len() != mesh.positions.len() || mesh.non_finite_uvs != 0 {
        return None;
    }
    let mut points: Vec<_> = mesh
        .uvs
        .iter()
        .zip(&mesh.positions)
        .map(|(uv, &p)| (uv.map(f32::to_bits), p))
        .collect();
    // Stable ordering pairs repeated UV islands in the original triangle order.
    points.sort_by_key(|&(uv, _)| uv);
    Some(points)
}

fn squared(v: Point) -> f32 {
    dot(v, v)
}

fn basis(origin: Point, along: Point, third: Point) -> [Point; 3] {
    let x = normalise(subtract(along, origin));
    let z = normalise(cross(x, subtract(third, origin)));
    [x, cross(z, x), z]
}

const fn transpose([[xx, xy, xz], [yx, yy, yz], [zx, zy, zz]]: [Point; 3]) -> [Point; 3] {
    [[xx, yx, zx], [xy, yy, zy], [xz, yz, zz]]
}

fn alignment(pairs: &[(Point, Point)], tolerance: f32) -> Option<Transform> {
    let &(origin, dest) = pairs.first()?;
    let far = |&(p, _)| squared(subtract(p, origin));
    let &(along, far_dest) = pairs.iter().max_by(|&p, &q| far(p).total_cmp(&far(q)))?;
    let base = normalise(subtract(along, origin));
    let height = |&(p, _)| squared(cross(base, subtract(p, origin)));
    let &(third, top_dest) = pairs
        .iter()
        .max_by(|&p, &q| height(p).total_cmp(&height(q)))?;
    if height(&(third, top_dest)) <= tolerance.powi(2) {
        return None;
    }
    let from = transpose(basis(origin, along, third));
    let to = transpose(basis(dest, far_dest, top_dest));
    let mut rows = Transform::IDENTITY.rows;
    for ((row, axis), offset) in rows.iter_mut().zip(to).zip(dest) {
        let xyz = from.map(|local| dot(axis, local));
        let [x, y, z] = xyz;
        *row = [x, y, z, offset - dot(xyz, origin)];
    }
    let transform = Transform { rows };
    (is_proper_rigid(transform)
        && pairs
            .iter()
            .all(|&(p, q)| squared(subtract(point(transform, p), q)) <= tolerance.powi(2)))
    .then_some(transform)
}
