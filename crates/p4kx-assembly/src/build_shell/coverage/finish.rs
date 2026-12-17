// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks visible finishes against the corresponding hull surfaces.

use p4kx_model::{Mesh, Transform};

use super::compound::Section;
use super::{Coverage, Depth, Faces, Grid, Layout, WorldBox, world_box};

fn bounds(panel: &Section<'_>) -> Option<WorldBox> {
    let points = panel
        .coarse
        .positions
        .iter()
        .chain(&panel.fine.positions)
        .map(|&point| world_box::transform_point(&panel.frame, point));
    WorldBox::around(points)
}

const fn confirmed(matched: usize, paired: usize) -> bool {
    paired >= super::MIN_COMPARISONS && paired * super::MIN_OVERLAP_DENOMINATOR >= matched
}

fn visible(
    frame: &Transform,
    mesh: &Mesh,
    grid: &Grid,
    depth: impl Fn(Depth) -> f64,
    finish: impl Fn(u16) -> bool,
    opaque: &impl Fn(u16) -> bool,
) -> Option<Vec<f64>> {
    let frame = Some(frame);
    let coat = Coverage::of(mesh, grid, frame, Faces::Both, &finish)?;
    let rest = Coverage::of(mesh, grid, frame, Faces::Both, &|id| {
        !finish(id) && opaque(id)
    })?;
    let rays = coat.planes.first()?.iter().zip(rest.planes.first()?);
    Some(
        rays.map(|(&paint, &base)| {
            let surface = depth(paint);
            if surface > depth(base) + grid.tolerance {
                surface
            } else {
                f64::NEG_INFINITY
            }
        })
        .collect(),
    )
}

/// Checks that a coarse tile hides a nearby underside finish present at both levels.
pub(in crate::build_shell) fn covered_underside(
    panel: &Section<'_>,
    tile: impl Fn(u16) -> bool,
    skin: impl Fn(u16) -> bool,
    opaque: impl Fn(u16) -> bool,
) -> Option<bool> {
    let frame = &panel.frame;
    let grid = Grid::new(panel.reference_bounds(&skin)?, Layout::Combined);
    let bottom = |[_, z]: Depth| z;
    let overlay = visible(frame, panel.coarse, &grid, bottom, &tile, &opaque)?;
    let shell = visible(frame, panel.coarse, &grid, bottom, &skin, &|id| {
        !tile(id) && opaque(id)
    })?;
    let reference = visible(frame, panel.fine, &grid, bottom, skin, &opaque)?;
    let rays = overlay.into_iter().zip(shell).zip(reference);
    let mut matched = 0;
    for ((outer, old), new) in rays {
        if !outer.is_finite() {
            continue;
        }
        for gap in [outer - old, outer - new] {
            if gap <= grid.tolerance || gap > grid.separation {
                return Some(false);
            }
        }
        matched += 1;
    }
    Some(matched >= super::MIN_COMPARISONS)
}

pub(in crate::build_shell) fn mirrored(
    panel: &Section<'_>,
    original: impl Fn(u16) -> bool,
    replacement: impl Fn(u16) -> bool,
    opaque: impl Fn(u16) -> bool,
) -> Option<bool> {
    let bounds = bounds(panel)?;
    let grid = Grid::new(bounds, Layout::Combined);
    if f64::from(bounds.min()[0] + bounds.max()[0]).abs() > grid.tolerance {
        return Some(false);
    }
    let bottom = |[_, z]: Depth| z;
    let before = visible(&panel.frame, panel.coarse, &grid, bottom, original, &opaque)?;
    let after = visible(
        &panel.frame,
        panel.fine,
        &grid,
        bottom,
        replacement,
        &opaque,
    )?;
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
    Some(confirmed(matched, paired))
}

/// Requires both reflected upper surfaces to confirm the finer finish on the right.
pub(in crate::build_shell) fn asymmetric(
    right: &Section<'_>,
    left: &Section<'_>,
    original: impl Fn(u16) -> bool,
    replacement: impl Fn(u16) -> bool,
    opaque: impl Fn(u16) -> bool,
) -> Option<bool> {
    let grid = Grid::new(bounds(right)?, Layout::Combined);
    let mut reflected = left.frame;
    let [lateral, ..] = &mut reflected.rows;
    for value in lateral {
        *value = -*value;
    }
    let top = |[z, _]: Depth| z;
    let candidate =
        |frame: &Transform, mesh: &Mesh| visible(frame, mesh, &grid, top, &replacement, &opaque);
    let before = visible(&right.frame, right.coarse, &grid, top, original, &opaque)?;
    let after = candidate(&right.frame, right.fine)?;
    let opposite = candidate(&reflected, left.coarse)?;
    let reference = candidate(&reflected, left.fine)?;
    let mut matched = 0;
    let mut paired = 0;
    let changes = before.into_iter().zip(after);
    let mirrors = opposite.into_iter().zip(reference);
    for ((old, new), (coarse, fine)) in changes.zip(mirrors) {
        if (old - new).abs() <= grid.separation {
            matched += 1;
            paired += usize::from(
                (old - coarse).abs() <= grid.separation && (old - fine).abs() <= grid.separation,
            );
        }
    }
    Some(confirmed(matched, paired))
}
