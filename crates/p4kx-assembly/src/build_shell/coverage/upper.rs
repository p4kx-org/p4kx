// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Tests whether the top of a small panel covers the supporting skin in hull coordinates.

use p4kx_model::{Mesh, Transform};

use super::{Comparison, Coverage, Faces, Footprint, Grid, Layout, WorldBox, world_box};

pub(in crate::build_shell) fn restored(
    coarse: [&Mesh; 2],
    fine: [&Mesh; 2],
    frames: [&Transform; 2],
    panel: impl Fn(u16) -> bool,
    skin: impl Fn(u16) -> bool,
) -> bool {
    let points = coarse[0]
        .positions
        .iter()
        .chain(&fine[0].positions)
        .map(|&point| world_box::transform_point(frames[0], point));
    let Some(bounds) = WorldBox::around(points) else {
        return false;
    };
    restored_in(bounds, coarse, fine, frames, panel, skin)
}

/// Compares the same upper panel within a shared hull-space footprint.
pub(in crate::build_shell) fn restored_in(
    bounds: WorldBox,
    coarse: [&Mesh; 2],
    fine: [&Mesh; 2],
    frames: [&Transform; 2],
    panel: impl Fn(u16) -> bool,
    skin: impl Fn(u16) -> bool,
) -> bool {
    let grid = Grid::new(bounds, Layout::Lined);
    let capture = |[top, base]: [&Mesh; 2]| {
        let outer = Coverage::of(top, &grid, Some(frames[0]), Faces::Both, &panel)?;
        let inner = Coverage::of(base, &grid, Some(frames[1]), Faces::Both, &skin)?;
        let [xy, _, _] = outer.planes;
        let [support, _, _] = inner.planes;
        Some(xy.into_iter().zip(support))
    };
    let (Some(before), Some(after)) = (capture(coarse), capture(fine)) else {
        return false;
    };
    let mut comparison = Comparison::default();
    let mut footprint = Footprint::default();
    for (([a, _], [b, _]), ([c, _], [d, _])) in before.zip(after) {
        let moved = (a - c).abs() > 2.0 * grid.separation;
        footprint.observe(a, c, moved);
        comparison.observe(b - a, d - c, &grid, moved);
    }
    let lost = footprint.original - footprint.aligned;
    footprint.aligned()
        && lost * super::FINE_FRACTION <= footprint.original
        && comparison.restored(grid.layout)
}
