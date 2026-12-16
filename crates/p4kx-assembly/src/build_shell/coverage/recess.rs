// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the rear depth of an opening relative to its original rim.

use super::compound::Section;
use super::{Coverage, Faces, Grid, Layout, WorldBox, world_box};

fn rim_bounds(section: &Section<'_>, rim: impl Fn(u16) -> bool) -> Option<WorldBox> {
    let mesh = section.fine;
    let mut bounds = None;
    for range in &mesh.submeshes {
        if rim(range.material_id) {
            for &index in mesh.submesh_indices(range)? {
                let point = *mesh.positions.get(usize::try_from(index).ok()?)?;
                WorldBox::grow(
                    &mut bounds,
                    world_box::transform_point(&section.frame, point),
                );
            }
        }
    }
    bounds
}

pub(in crate::build_shell) fn open(
    section: &Section<'_>,
    rim: impl Fn(u16) -> bool,
    cap: impl Fn(u16) -> bool,
    inner: impl Fn(u16) -> bool,
) -> Option<bool> {
    // The central quarter of the width and height lies inside the rim, clear of its bevel.
    let bounds = rim_bounds(section, rim)?;
    let [min_x, min_y, min_z] = bounds.min();
    let [max_x, max_y, max_z] = bounds.max();
    let inset = |a: f32, b: f32| (b - a).mul_add(3. / 8., a);
    let low = [inset(min_x, max_x), min_y, inset(min_z, max_z)];
    let high = [inset(max_x, min_x), max_y, inset(max_z, min_z)];
    let grid = Grid::new(WorldBox::around([low, high])?, Layout::Pair);
    let frame = Some(&section.frame);
    let before = Coverage::of(section.coarse, &grid, frame, Faces::Both, &cap)?;
    let after = Coverage::of(section.fine, &grid, frame, Faces::Both, &inner)?;
    let full = Coverage::of(section.fine, &grid, frame, Faces::Both, &|_| true)?;
    let [near, far] = [min_y, max_y].map(f64::from);
    let mut rear = before
        .planes
        .last()?
        .iter()
        .zip(after.planes.last()?)
        .zip(full.planes.last()?);
    Some(
        min_x < max_x
            && min_z < max_z
            && near < far
            && rear.all(|((a, b), c)| {
                a[1] > -near && b[1].is_finite() && b[1] < -far && c[1] - b[1] <= grid.tolerance
            }),
    )
}
