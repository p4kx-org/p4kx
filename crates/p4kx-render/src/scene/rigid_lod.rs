// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;

use p4kx_extraction::model::{Lod, Mesh, Node};

use super::{Bounds, Rows, apply, multiply, rows3, world_transforms};

const ROTATION_TOLERANCE: f32 = 1.0e-5;
const PIVOT_TOLERANCE_M: f32 = 0.001;
const BOUNDS_TOLERANCE_M: f32 = 0.01;

#[derive(Default)]
struct Pair<'a> {
    left: Option<&'a Mesh>,
    right: Option<&'a Mesh>,
    ambiguous: bool,
}

/// Returns mesh placements for this level without changing the hierarchy or its helper frames.
pub(crate) fn placements(nodes: &[Node], lod: &Lod) -> Vec<Rows> {
    let mut world = world_transforms(nodes);
    if lod.level == 0 {
        return world;
    }
    let mut pairs = HashMap::new();
    for mesh in &lod.meshes {
        let Some(node) = nodes.get(mesh.node) else {
            continue;
        };
        let Some(parent) = node.parent.filter(|&index| index < nodes.len()) else {
            continue;
        };
        let Some((stem, side @ ("left" | "right"))) = node.name.rsplit_once('_') else {
            continue;
        };
        if stem.is_empty() {
            continue;
        }
        let pair = pairs.entry((parent, stem)).or_insert_with(Pair::default);
        let slot = if side == "left" {
            &mut pair.left
        } else {
            &mut pair.right
        };
        pair.ambiguous |= slot.replace(mesh).is_some();
    }
    for Pair {
        left,
        right,
        ambiguous,
    } in pairs.into_values()
    {
        if let (Some(left), Some(right), false) = (left, right, ambiguous)
            && let Some((index, correction)) = correction(left, right, &world)
            && let Some(rows) = world.get_mut(index)
        {
            *rows = correction;
        }
    }
    world
}

fn correction(left: &Mesh, right: &Mesh, world: &[Rows]) -> Option<(usize, Rows)> {
    if left.influences.is_some()
        || right.influences.is_some()
        || left.indices.is_empty()
        || left.indices.len() != right.indices.len()
        || !left
            .submeshes
            .iter()
            .map(|s| s.material_id)
            .eq(right.submeshes.iter().map(|s| s.material_id))
    {
        return None;
    }
    let a = world.get(left.node)?;
    let b = world.get(right.node)?;
    let pivot_a = a.map(|row| row[3]);
    let pivot_b = b.map(|row| row[3]);
    if pivot_a[0] >= 0.0
        || pivot_b[0] <= 0.0
        || !close(mirror(pivot_a), pivot_b, PIVOT_TOLERANCE_M)
        || quarter_turn(a)? != -quarter_turn(b)?
    {
        return None;
    }
    let left_bounds = bounds(left, a)?;
    let right_bounds = bounds(right, b)?;
    let (mesh, matrix, reference) = match (
        distance(left_bounds, pivot_a),
        distance(right_bounds, pivot_b),
    ) {
        (x, y) if x > left_bounds.radius() * 2.0 && y <= BOUNDS_TOLERANCE_M => {
            (left, a, right_bounds)
        }
        (x, y) if y > right_bounds.radius() * 2.0 && x <= BOUNDS_TOLERANCE_M => {
            (right, b, left_bounds)
        }
        _ => return None,
    };
    // Undo an extra model-space turn, including its effect on the translation.
    let [[xx, xy, xz], [yx, yy, yz], [zx, zy, zz]] = rows3(matrix);
    let inverse = [[xx, yx, zx, 0.0], [xy, yy, zy, 0.0], [xz, yz, zz, 0.0]];
    let candidate = multiply(&inverse, matrix);
    let corrected = bounds(mesh, &candidate)?;
    mirrored(corrected, reference).then_some((mesh.node, candidate))
}

fn quarter_turn(matrix: &Rows) -> Option<i8> {
    let sign = if matrix[2][1].is_sign_positive() {
        1_i8
    } else {
        -1_i8
    };
    let direction = f32::from(sign);
    let turn = [
        [1.0, 0.0, 0.0],
        [0.0, 0.0, -direction],
        [0.0, direction, 0.0],
    ];
    rows3(matrix)
        .into_iter()
        .zip(turn)
        .all(|(row, expected)| close(row, expected, ROTATION_TOLERANCE))
        .then_some(sign)
}

fn bounds(mesh: &Mesh, matrix: &Rows) -> Option<Bounds> {
    let mut bounds = Bounds::EMPTY;
    for position in &mesh.positions {
        let point = apply(matrix, *position);
        if !point.into_iter().all(f32::is_finite) {
            return None;
        }
        bounds.include(point);
    }
    bounds.is_valid().then_some(bounds)
}

fn distance(bounds: Bounds, pivot: [f32; 3]) -> f32 {
    pivot
        .into_iter()
        .zip(bounds.min)
        .zip(bounds.max)
        .map(|((v, min), max)| (min - v).max(v - max))
        .fold(0.0, f32::max)
}

fn mirror([x, y, z]: [f32; 3]) -> [f32; 3] {
    [-x, y, z]
}

fn close(a: [f32; 3], b: [f32; 3], tolerance: f32) -> bool {
    a.into_iter()
        .zip(b)
        .all(|(x, y)| (x - y).abs() <= tolerance)
}

fn mirrored(a: Bounds, b: Bounds) -> bool {
    let [x_min, y_min, z_min] = a.min;
    let [x_max, y_max, z_max] = a.max;
    close([-x_max, y_min, z_min], b.min, BOUNDS_TOLERANCE_M)
        && close([-x_min, y_max, z_max], b.max, BOUNDS_TOLERANCE_M)
}

#[cfg(test)]
mod tests;
