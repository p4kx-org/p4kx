// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Compares a two-sided panel and its supporting frame from the local positive X axis.

use p4kx_model::Mesh;

use super::{Comparison, Coverage, Faces, Footprint, Grid, Layout, WorldBox};

pub(in crate::build_shell) fn restored(
    coarse: &Mesh,
    fine: &Mesh,
    paint: impl Fn(u16) -> bool,
    structure: impl Fn(u16) -> bool,
) -> bool {
    let points = coarse.positions.iter().chain(&fine.positions).copied();
    let Some(bounds) = WorldBox::around(points) else {
        return false;
    };
    let grid = Grid::new(bounds, Layout::Combined);
    let capture = |mesh: &Mesh| {
        let panel = Coverage::of(mesh, &grid, None, Faces::Both, &paint)?;
        let frame = Coverage::of(mesh, &grid, None, Faces::Both, &structure)?;
        let [_, skin, _] = panel.planes;
        let [_, lining, _] = frame.planes;
        Some(skin.into_iter().zip(lining))
    };
    let (Some(before), Some(after)) = (capture(coarse), capture(fine)) else {
        return false;
    };
    let mut comparison = Comparison::default();
    let mut footprint = Footprint::default();
    for (([a, _], [b, _]), ([c, _], [d, _])) in before.zip(after) {
        let moved = (a - c).abs() > 2.0 * grid.separation;
        footprint.observe(a, c, moved);
        // Keep holes in the original panel's silhouette. More detailed framing can extend beyond it.
        if a.is_finite() {
            comparison.observe(b - a, d - c, &grid, moved);
        }
    }
    footprint.aligned() && comparison.restored(grid.layout)
}
