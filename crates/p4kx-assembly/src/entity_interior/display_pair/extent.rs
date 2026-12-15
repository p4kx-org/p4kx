// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::{Model, Transform};

pub(super) struct Extent([[f32; 2]; 3]);

impl Extent {
    pub(super) fn of(model: &Model, lod: u32, frame: &Transform) -> Option<Self> {
        let mut axes = [[f32::INFINITY, f32::NEG_INFINITY]; 3];
        for mesh in &model.nearest_lod(lod)?.meshes {
            let mut local = Transform::IDENTITY;
            let mut rooted = false;
            for (_, node) in model.node_ancestors(mesh.node) {
                local = node.transform.then(&local);
                rooted = node.parent.is_none();
            }
            if !rooted || mesh.influences.is_some() {
                return None;
            }
            let placed = frame.then(&local);
            for &[x, y, z] in &mesh.positions {
                for ([lo, hi], [a, b, c, d]) in axes.iter_mut().zip(placed.rows) {
                    let v = a.mul_add(x, b.mul_add(y, c.mul_add(z, d)));
                    if !v.is_finite() {
                        return None;
                    }
                    *lo = lo.min(v);
                    *hi = hi.max(v);
                }
            }
        }
        axes.iter().all(|[lo, hi]| lo <= hi).then_some(Self(axes))
    }

    pub(super) fn contains(&self, other: &Self) -> bool {
        self.0
            .iter()
            .zip(&other.0)
            .all(|([a, b], [c, d])| a <= c && d <= b)
    }

    pub(super) fn gap(&self, other: &Self) -> f32 {
        self.0
            .iter()
            .zip(other.0)
            .map(|([a, b], [c, d])| (a - d).max(c - b))
            .fold(0.0, f32::max)
    }

    pub(super) fn separate(&self, other: &Self) -> bool {
        self.gap(other) > 0.0
    }

    pub(super) fn span(&self) -> f32 {
        self.0.iter().map(|[a, b]| b - a).fold(0.0, f32::max)
    }
}
