// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the depth of a recess against its rim or lining.

use p4kx_model::{Mesh, Transform};

use super::compound::Section;
use super::{Coverage, Depth, Faces, Grid, Layout, WorldBox};

fn top(
    grid: &Grid,
    mesh: &Mesh,
    frame: &Transform,
    material: impl Fn(u16) -> bool,
) -> Option<Vec<Depth>> {
    let [xy, _, _] = Coverage::of(mesh, grid, Some(frame), Faces::Both, &material)?.planes;
    Some(xy)
}

#[derive(Clone, Copy)]
pub(in crate::build_shell) enum Lining {
    Retained,
    Replaced,
}

/// Checks that opening the deck exposes its lining without exposing a new gap.
pub(in crate::build_shell) fn uncovered(
    deck: &Section<'_>,
    base: &Section<'_>,
    source: Lining,
    cap: impl Fn(u16) -> bool,
    lining: impl Fn(u16) -> bool,
) -> Option<bool> {
    let grid = Grid::new(deck.reference_bounds(&cap)?, Layout::Combined);
    let before = top(&grid, deck.coarse, &deck.frame, cap)?;
    let after = top(&grid, deck.fine, &deck.frame, |_| true)?;
    let visible = |mesh| {
        let floors = top(&grid, mesh, &base.frame, &lining)?;
        let covers = top(&grid, mesh, &base.frame, |id| !lining(id))?;
        Some(
            floors
                .into_iter()
                .zip(covers)
                .map(|([floor, _], [cover, _])| {
                    if floor > cover {
                        floor
                    } else {
                        f64::NEG_INFINITY
                    }
                }),
        )
    };
    let inner = visible(base.coarse)?;
    let reference = visible(base.fine)?;
    let tolerance = match source {
        Lining::Retained => grid.tolerance,
        Lining::Replaced => grid.separation,
    };
    let shell = before.into_iter().zip(after);
    let exposed = shell.zip(inner.zip(reference)).filter(
        |&(([cover, _], [surface, _]), (floor, original))| {
            cover - floor > grid.separation
                && surface < floor - grid.tolerance
                && (original - floor).abs() <= tolerance
                && (matches!(source, Lining::Retained)
                    || (cover - original > grid.separation && surface < original - grid.tolerance))
        },
    );
    Some(exposed.count() >= super::MIN_COMPARISONS)
}

pub(in crate::build_shell) fn open(
    section: &Section<'_>,
    rim: impl Fn(u16) -> bool,
    cap: impl Fn(u16) -> bool,
    inner: impl Fn(u16) -> bool,
) -> Option<bool> {
    // The central quarter of the width and height lies inside the rim, clear of its bevel.
    let bounds = section.reference_bounds(rim)?;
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
