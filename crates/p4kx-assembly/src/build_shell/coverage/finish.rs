// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks visible finishes against the corresponding hull surfaces.

use p4kx_model::{Mesh, Transform};

use super::compound::{Outside, Section};
use super::{Coverage, Faces, Grid, Layout, WorldBox, world_box};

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
    outside: Outside,
    finish: impl Fn(u16) -> bool,
    opaque: &impl Fn(u16) -> bool,
) -> Option<Vec<f64>> {
    let frame = Some(frame);
    let coat = Coverage::of(mesh, grid, frame, Faces::Both, &finish)?;
    let rest = Coverage::of(mesh, grid, frame, Faces::Both, &|id| {
        !finish(id) && opaque(id)
    })?;
    let rays = outside.plane(&coat).iter().zip(outside.plane(&rest));
    Some(
        rays.map(|(&paint, &base)| {
            let surface = outside.depth(paint);
            if surface > outside.depth(base) + grid.tolerance {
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
    let bottom = Outside::Lower;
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

#[derive(Clone, Copy)]
pub(in crate::build_shell) enum DepthChange {
    Flush,
    FlushUpperStrip,
    Recessed,
    Raised,
}

fn mirror_grid(bounds: WorldBox, change: DepthChange) -> Option<Grid> {
    let grid = match change {
        DepthChange::Flush => Grid::new(bounds, Layout::Lined),
        DepthChange::Raised => {
            let [left, front, low] = bounds.min();
            let [right, rear, high] = bounds.max();
            // Centre the rays on the hull axis when the side extents differ by less than a cell.
            if (left + right).abs() * f32::from(super::COMBINED_RESOLUTION) >= right - left {
                return None;
            }
            let radius = right.max(-left);
            let centred = WorldBox::around([[-radius, front, low], [radius, rear, high]])?;
            Grid::new(centred, Layout::Lined)
        }
        // Thin upper trim spans only a fraction of a standard cell.
        DepthChange::FlushUpperStrip => {
            Grid::with_resolution(bounds, Layout::Lined, 4 * super::COMBINED_RESOLUTION)
        }
        // Narrow recessed strips need two samples per axis within a standard cell.
        DepthChange::Recessed => {
            Grid::with_resolution(bounds, Layout::Lined, 2 * super::COMBINED_RESOLUTION)
        }
    };
    if !matches!(change, DepthChange::Raised)
        && f64::from(bounds.min()[0] + bounds.max()[0]).abs() > grid.tolerance
    {
        return None;
    }
    Some(grid)
}

pub(in crate::build_shell) fn mirrored(
    panel: &Section<'_>,
    change: DepthChange,
    original: impl Fn(u16) -> bool,
    replacement: impl Fn(u16) -> bool,
    opaque: impl Fn(u16) -> bool,
) -> Option<bool> {
    let bounds = bounds(panel)?;
    let Some(grid) = mirror_grid(bounds, change) else {
        return Some(false);
    };
    let side = if matches!(change, DepthChange::FlushUpperStrip) {
        Outside::Upper
    } else {
        Outside::Lower
    };
    let before = visible(&panel.frame, panel.coarse, &grid, side, original, &opaque)?;
    let after = visible(&panel.frame, panel.fine, &grid, side, replacement, &opaque)?;
    let width = grid.axes.first()?.len();
    let mut matched = 0;
    let mut paired = 0;
    for (a, b) in before.chunks_exact(width).zip(after.chunks_exact(width)) {
        let changed = |(&old, &new): (&f64, &f64)| match change {
            DepthChange::Flush | DepthChange::FlushUpperStrip => {
                (old - new).abs() <= grid.tolerance
            }
            DepthChange::Recessed | DepthChange::Raised => {
                let depth = if matches!(change, DepthChange::Raised) {
                    new - old
                } else {
                    old - new
                };
                depth > grid.tolerance && depth <= grid.separation
            }
        };
        let row = || a.iter().zip(b).map(changed);
        for (left, right) in row().zip(row().rev()) {
            matched += usize::from(left);
            paired += usize::from(left && right);
        }
    }
    Some(confirmed(matched, paired))
}

#[derive(Clone, Copy)]
pub(in crate::build_shell) enum Area {
    RightPanel(Outside),
    Paired(Outside),
    TipDecals,
}

/// Checks both exposed finishes against a common reflected reference.
pub(in crate::build_shell) fn reflected(
    right: &Section<'_>,
    left: &Section<'_>,
    area: Area,
    original: impl Fn(u16) -> bool,
    replacement: impl Fn(u16) -> bool,
    opaque: impl Fn(u16) -> bool,
) -> Option<bool> {
    let grid = match area {
        Area::RightPanel(_) => Grid::new(bounds(right)?, Layout::Combined),
        Area::Paired(_) | Area::TipDecals => {
            let mut grid = Grid::new(right.reference_bounds(&replacement)?, Layout::Lined);
            if matches!(area, Area::TipDecals) {
                // A decal can sit less than one millimetre above its paint.
                grid.tolerance = 0.;
            }
            grid
        }
    };
    let mut reflected = left.frame;
    let [lateral, ..] = &mut reflected.rows;
    for value in lateral {
        *value = -*value;
    }
    let side = match area {
        Area::RightPanel(side) | Area::Paired(side) => side,
        Area::TipDecals => Outside::Upper,
    };
    let candidate =
        |frame: &Transform, mesh: &Mesh| visible(frame, mesh, &grid, side, &replacement, &opaque);
    let before = visible(&right.frame, right.coarse, &grid, side, &original, &opaque)?;
    let after = candidate(&right.frame, right.fine)?;
    let opposite = match area {
        Area::RightPanel(_) => candidate(&reflected, left.coarse)?,
        Area::Paired(_) | Area::TipDecals => {
            visible(&reflected, left.coarse, &grid, side, original, &opaque)?
        }
    };
    let reference = candidate(&reflected, left.fine)?;
    let mut matched = 0;
    let mut paired = 0;
    let changes = before.into_iter().zip(after);
    let mirrors = opposite.into_iter().zip(reference);
    for ((old, new), (coarse, fine)) in changes.zip(mirrors) {
        if (old - new).abs() <= grid.separation {
            matched += 1;
            let aligned =
                (old - coarse).abs() <= grid.separation && (old - fine).abs() <= grid.separation;
            let consistent = matches!(area, Area::RightPanel(_))
                || ((coarse - fine).abs() <= grid.separation
                    && (new - fine).abs() <= grid.separation);
            paired += usize::from(aligned && consistent);
        }
    }
    Some(confirmed(matched, paired))
}

/// Requires coincident, exposed finishes on the port side of the aft quarter.
pub(in crate::build_shell) fn port_stern(
    panel: &Section<'_>,
    original: impl Fn(u16) -> bool,
    replacement: impl Fn(u16) -> bool,
    opaque: impl Fn(u16) -> bool,
) -> Option<bool> {
    let hull = bounds(panel)?;
    let [x, y, z] = hull.max();
    let [_, aft, _] = hull.min();
    let region = WorldBox::around([hull.min(), [x, aft + (y - aft) / 4.0, z]])?;
    // The thin strip spans only a few rows of the side projection.
    let grid = Grid::with_resolution(region, Layout::Combined, 2 * super::COMBINED_RESOLUTION);
    let frame = &panel.frame;
    let before = visible(frame, panel.coarse, &grid, Outside::Left, original, &opaque)?;
    let after = visible(
        frame,
        panel.fine,
        &grid,
        Outside::Left,
        replacement,
        &opaque,
    )?;
    let matches = before
        .into_iter()
        .zip(after)
        .filter(|(a, b)| (a - b).abs() <= grid.tolerance);
    Some(matches.count() >= super::MIN_COMPARISONS)
}

/// Confirms that nearby structural trim covers the majority of the exposed underside paint.
pub(in crate::build_shell) fn lower_trim(
    panel: &Section<'_>,
    paint: impl Fn(u16) -> bool,
    trim: impl Fn(u16) -> bool,
    opaque: impl Fn(u16) -> bool,
) -> Option<bool> {
    let grid = Grid::new(bounds(panel)?, Layout::Lined);
    let frame = &panel.frame;
    let before = visible(frame, panel.coarse, &grid, Outside::Lower, paint, &|id| {
        trim(id) || opaque(id)
    })?;
    let after = visible(frame, panel.fine, &grid, Outside::Lower, trim, &opaque)?;
    let mut exposed = 0;
    let mut covered = 0;
    for (old, new) in before.into_iter().zip(after) {
        if old.is_finite() {
            exposed += 1;
            let gap = new - old;
            covered += usize::from(gap > grid.tolerance && gap <= grid.separation);
        }
    }
    Some(confirmed(exposed, covered))
}
