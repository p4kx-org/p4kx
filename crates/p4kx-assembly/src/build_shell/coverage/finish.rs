// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Compares mirrored changes of finish on the same exposed underside.

use p4kx_model::Mesh;

use super::compound::Section;
use super::{Coverage, Faces, Grid, Layout, WorldBox, world_box};

fn visible(
    panel: &Section<'_>,
    mesh: &Mesh,
    grid: &Grid,
    finish: impl Fn(u16) -> bool,
    opaque: &impl Fn(u16) -> bool,
) -> Option<Vec<f64>> {
    let frame = Some(&panel.frame);
    let coat = Coverage::of(mesh, grid, frame, Faces::Both, &finish)?;
    let rest = Coverage::of(mesh, grid, frame, Faces::Both, &|id| {
        !finish(id) && opaque(id)
    })?;
    let underside = coat.planes.first()?.iter().zip(rest.planes.first()?);
    Some(
        underside
            .map(|(a, b)| {
                if a[1] > b[1] + grid.tolerance {
                    a[1]
                } else {
                    f64::NEG_INFINITY
                }
            })
            .collect(),
    )
}

pub(in crate::build_shell) fn mirrored(
    panel: &Section<'_>,
    original: impl Fn(u16) -> bool,
    replacement: impl Fn(u16) -> bool,
    opaque: impl Fn(u16) -> bool,
) -> Option<bool> {
    let points = panel
        .coarse
        .positions
        .iter()
        .chain(&panel.fine.positions)
        .map(|&point| world_box::transform_point(&panel.frame, point));
    let bounds = WorldBox::around(points)?;
    let grid = Grid::new(bounds, Layout::Combined);
    if f64::from(bounds.min()[0] + bounds.max()[0]).abs() > grid.tolerance {
        return Some(false);
    }
    let before = visible(panel, panel.coarse, &grid, original, &opaque)?;
    let after = visible(panel, panel.fine, &grid, replacement, &opaque)?;
    let width = grid.axes.first()?.len();
    let mut matched = 0;
    let mut paired = 0;
    for (a, b) in before.chunks_exact(width).zip(after.chunks_exact(width)) {
        let changed = |(&old, &new): (&f64, &f64)| (old - new).abs() <= grid.tolerance;
        let row = || a.iter().zip(b).map(changed);
        for (left, right) in row().zip(row().rev()) {
            matched += usize::from(left);
            paired += usize::from(left && right);
        }
    }
    Some(paired >= super::MIN_COMPARISONS && paired * super::MIN_OVERLAP_DENOMINATOR >= matched)
}
