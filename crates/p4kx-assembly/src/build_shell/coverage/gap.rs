// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks for a missing patch in the projected footprint of a rigid shell.

use super::compound::Section;
use super::{Coverage, Depth, Faces, Footprint, Grid, Layout, WorldBox, world_box};

fn patches(before: &[Depth], after: &[Depth], width: usize) -> usize {
    let mut count = 0;
    let gained = |(a, b): (&Depth, &Depth)| !a[0].is_finite() && b[0].is_finite();
    // Require adjoining hits in both directions so an isolated edge sample cannot qualify.
    let rows = before.chunks_exact(width).zip(after.chunks_exact(width));
    for ((a, b), (c, d)) in rows.clone().zip(rows.skip(1)) {
        let top = a.iter().zip(b).map(gained);
        let bottom = c.iter().zip(d).map(gained);
        let mut last = false;
        for (above, below) in top.zip(bottom) {
            let both = above && below;
            if both && last {
                count += 1;
            }
            last = both;
        }
    }
    count
}

fn filled(before: &[Depth], after: &[Depth], width: usize) -> bool {
    patches(before, after, width) > 0
}

fn improves(before: &[Depth], after: &[Depth], width: usize, pitch: f64) -> bool {
    let mut footprint = Footprint::default();
    for (&a, &b) in before.iter().flatten().zip(after.iter().flatten()) {
        footprint.observe(a, b, (a - b).abs() > pitch);
    }
    footprint.aligned() && patches(before, after, width) > patches(after, before, width)
}

/// Compares a flat deck in plan so its narrow edges do not dominate the surface area.
pub(in crate::build_shell) fn deck(
    section: &Section<'_>,
    include: impl Fn(u16) -> bool,
) -> Option<bool> {
    in_plan(section, include, 2 * super::COMBINED_RESOLUTION)
}

/// Checks a moving flap against its own footprint, allowing for its sloped edges.
pub(in crate::build_shell) fn flap(
    section: &Section<'_>,
    include: impl Fn(u16) -> bool,
) -> Option<bool> {
    in_plan(section, include, 2 * super::PAIR_RESOLUTION)
}

fn in_plan(section: &Section<'_>, include: impl Fn(u16) -> bool, resolution: u16) -> Option<bool> {
    // Two samples per axis resolve a contiguous patch within one standard cell.
    let frame = &section.frame;
    let points = section
        .coarse
        .positions
        .iter()
        .chain(&section.fine.positions)
        .map(|&point| world_box::transform_point(frame, point));
    let grid = Grid::with_resolution(WorldBox::around(points)?, Layout::Combined, resolution);
    let plan = |mesh| {
        let [xy, _, _] = Coverage::of(mesh, &grid, Some(frame), Faces::Both, &include)?.planes;
        Some(xy)
    };
    Some(improves(
        &plan(section.coarse)?,
        &plan(section.fine)?,
        usize::from(resolution),
        2.0 * grid.separation,
    ))
}

pub(in crate::build_shell) fn restored(
    section: &Section<'_>,
    include: impl Fn(u16) -> bool,
) -> Option<bool> {
    let points = section
        .coarse
        .positions
        .iter()
        .chain(&section.fine.positions)
        .copied();
    let grid = Grid::new(WorldBox::around(points)?, Layout::Combined);
    let capture = |mesh| Coverage::of(mesh, &grid, None, Faces::Both, &include);
    let before = capture(section.coarse)?;
    let after = capture(section.fine)?;
    let mut footprint = Footprint::default();
    for (a, b) in before.depths().zip(after.depths()) {
        footprint.observe(a, b, (a - b).abs() > 2.0 * grid.separation);
    }
    let width = grid.axes.first()?.len();
    Some(
        footprint.aligned()
            && before
                .planes
                .iter()
                .zip(&after.planes)
                .any(|(a, b)| filled(a, b, width)),
    )
}

#[cfg(test)]
mod tests {
    use super::{Depth, filled, improves};

    #[test]
    fn deck_requires_a_net_gain_in_aligned_patches() {
        let mut coarse = [HIT; 36];
        for i in [0, 1, 6, 7] {
            coarse[i] = EMPTY;
        }
        let mut fine = [HIT; 36];
        assert!(improves(&coarse, &fine, 6, 1.0));
        for i in [28, 29, 34, 35] {
            fine[i] = EMPTY;
        }
        assert!(!improves(&coarse, &fine, 6, 1.0));
        assert!(!improves(&coarse, &[[2., -2.]; 36], 6, 1.0));
    }

    const EMPTY: Depth = [f64::NEG_INFINITY; 2];
    const HIT: Depth = [0.0; 2];

    #[test]
    fn only_a_newly_covered_square_counts() {
        let before = [EMPTY; 9];
        let mut patch = before;
        for i in [4, 5, 7, 8] {
            patch[i] = HIT;
        }
        assert!(filled(&before, &patch, 3));
        assert!(!filled(&patch, &before, 3));
        assert!(!filled(&patch, &patch, 3));
        patch[4] = EMPTY;
        assert!(!filled(&before, &patch, 3));
    }

    #[test]
    fn edge_samples_are_not_a_patch() {
        for indices in [[0, 1, 2, 3], [2, 3, 5, 6], [0, 2, 4, 8]] {
            let mut after = [EMPTY; 9];
            for i in indices {
                after[i] = HIT;
            }
            assert!(!filled(&[EMPTY; 9], &after, 3));
        }
    }
}
