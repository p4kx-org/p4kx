// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Recovery of rigid LOD geometry stored outside its node's local frame.

mod mirrored;

use crate::vector::cross;
use crate::{Mesh, NmcFrame, NmcFrames, Transform};

// Allow up to one centimetre of quantisation and simplification error per box face.
const BOUNDS_EPSILON: f32 = 0.01;
const ROTATION_EPSILON: f32 = 1e-5;

/// Confirms local-space corrections against the unmodified meshes of one LOD.
pub(crate) fn recover_local_space(frames: NmcFrames<'_>, meshes: &mut [Mesh]) {
    // A repaired mesh cannot serve as evidence for another repair.
    let mut corrections = Vec::new();
    for (index, mesh) in meshes.iter().enumerate() {
        if let Some(transform) = correction(frames, meshes, mesh) {
            corrections.push((index, transform));
        }
    }
    for (index, transform) in corrections {
        if let Some(mesh) = meshes.get_mut(index) {
            apply(transform, mesh);
        }
    }
}

fn correction(frames: NmcFrames<'_>, meshes: &[Mesh], mesh: &Mesh) -> Option<Transform> {
    let frame = frames.frame(mesh.node)?;
    let target = Bounds::authored(frame, mesh)?;
    let transform = Transform {
        rows: frame
            .companion_matrix_bits()
            .map(|row| row.map(f32::from_bits)),
    };
    if transform.is_identity() || !is_proper_rigid(transform) {
        return None;
    }
    let mut raw = Bounds::EMPTY;
    let mut candidate = Bounds::EMPTY;
    for &vertex in &mesh.positions {
        raw.include(vertex);
        // Once the raw box touches the node, adding more points cannot separate them.
        if !target.disjoint(&raw, BOUNDS_EPSILON) {
            return None;
        }
        let mapped = point(transform, vertex);
        if !mapped.iter().all(|v| v.is_finite()) {
            return None;
        }
        candidate.include(mapped);
    }
    if target.matches_faces(&candidate) {
        return Some(transform);
    }

    // Simplification can move both faces together. Require an independent instance of
    // the same shape and materials in the same LOD to confirm that offset.
    let radius = target.half_extents().fold(0.0, f32::max);
    (target.disjoint(&raw, radius)
        && !target.disjoint(&candidate, BOUNDS_EPSILON)
        && target.matches_size(&candidate)
        && meshes.iter().any(|other| {
            let Some(other_frame) = frames.frame(other.node) else {
                return false;
            };
            other.node != mesh.node
                && frame.geometry_type() == other_frame.geometry_type()
                && mesh
                    .submeshes
                    .iter()
                    .map(|sub| sub.material_id)
                    .eq(other.submeshes.iter().map(|sub| sub.material_id))
                && target.confirmed_by(&candidate, other_frame, other)
        }))
    .then_some(transform)
    .or_else(|| mirrored::correction(frames, meshes, mesh, &target))
}

fn apply(transform: Transform, mesh: &mut Mesh) {
    for position in &mut mesh.positions {
        *position = point(transform, *position);
    }
    if let Some(normals) = &mut mesh.normals {
        for normal in normals {
            *normal = direction(transform, *normal);
        }
    }
    if let Some(tangents) = &mut mesh.tangents {
        for [x, y, z, _] in tangents {
            [*x, *y, *z] = direction(transform, [*x, *y, *z]);
        }
    }
}

struct Bounds {
    min: [f32; 3],
    max: [f32; 3],
}

impl Bounds {
    const EMPTY: Self = Self {
        min: [f32::INFINITY; 3],
        max: [f32::NEG_INFINITY; 3],
    };

    fn include(&mut self, vertex: [f32; 3]) {
        for ((lo, hi), value) in self.min.iter_mut().zip(&mut self.max).zip(vertex) {
            *lo = lo.min(value);
            *hi = hi.max(value);
        }
    }

    fn authored(frame: NmcFrame<'_>, mesh: &Mesh) -> Option<Self> {
        if mesh.influences.is_some() || mesh.positions.is_empty() || frame.is_helper() {
            return None;
        }
        let [min, max] = frame.local_bounds();
        min.iter()
            .zip(max)
            .all(|(&lo, hi)| lo.is_finite() && hi.is_finite() && lo < hi)
            .then_some(Self { min, max })
    }

    fn disjoint(&self, other: &Self, margin: f32) -> bool {
        let below = |a: &Self, b: &Self| a.max.iter().zip(b.min).any(|(hi, lo)| lo - hi > margin);
        below(self, other) || below(other, self)
    }

    fn matches_faces(&self, other: &Self) -> bool {
        [self.min, self.max]
            .into_iter()
            .flatten()
            .zip([other.min, other.max].into_iter().flatten())
            .all(|(value, expected)| (value - expected).abs() <= BOUNDS_EPSILON)
    }

    fn half_extents(&self) -> impl Iterator<Item = f32> {
        self.min
            .iter()
            .zip(self.max)
            .map(|(lo, hi)| (hi - lo) * 0.5)
    }

    fn center(&self) -> impl Iterator<Item = f32> {
        self.min
            .iter()
            .zip(self.max)
            .map(|(lo, hi)| (hi + lo) * 0.5)
    }

    fn matches_size(&self, other: &Self) -> bool {
        self.half_extents()
            .zip(other.half_extents())
            .all(|(a, b)| (a - b).abs() <= BOUNDS_EPSILON)
    }

    fn confirmed_by(&self, candidate: &Self, frame: NmcFrame<'_>, mesh: &Mesh) -> bool {
        let Some(reference) = Self::authored(frame, mesh) else {
            return false;
        };
        if !self.matches_faces(&reference) {
            return false;
        }
        let mut actual = Self::EMPTY;
        for &vertex in &mesh.positions {
            actual.include(vertex);
        }
        !reference.disjoint(&actual, BOUNDS_EPSILON)
            && candidate.matches_size(&actual)
            && candidate
                .center()
                .zip(actual.center())
                .all(|(a, b)| (a - b).abs() <= BOUNDS_EPSILON)
    }
}

fn is_proper_rigid(transform: Transform) -> bool {
    let [x, y, z] = transform.rows.map(|[a, b, c, _]| [a, b, c]);
    [x, y, z]
        .iter()
        .all(|&row| (dot(row, row) - 1.0).abs() <= ROTATION_EPSILON)
        && dot(x, y).abs() <= ROTATION_EPSILON
        && cross(x, y)
            .iter()
            .zip(z)
            .all(|(a, b)| (a - b).abs() <= ROTATION_EPSILON)
}

fn dot([ax, ay, az]: [f32; 3], [bx, by, bz]: [f32; 3]) -> f32 {
    ax.mul_add(bx, ay.mul_add(by, az * bz))
}

fn direction(transform: Transform, vector: [f32; 3]) -> [f32; 3] {
    transform.rows.map(|[a, b, c, _]| dot([a, b, c], vector))
}

fn point(transform: Transform, vertex: [f32; 3]) -> [f32; 3] {
    transform
        .rows
        .map(|[a, b, c, t]| dot([a, b, c], vertex) + t)
}
