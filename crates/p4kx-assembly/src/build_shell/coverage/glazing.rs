// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Measures the spacing between both sides of a curved window.

use super::compound::{Outside, Section};
use super::{Coverage, Faces, Grid, Layout, MIN_COMPARISONS, MIN_OVERLAP_DENOMINATOR};

pub(in crate::build_shell) fn separated(
    pane: &Section<'_>,
    outer: impl Fn(u16) -> bool,
    inner: impl Fn(u16) -> bool,
) -> Option<bool> {
    let bounds = pane.reference_bounds(&outer)?;
    let grid = Grid::new(bounds, Layout::Lined);
    let measure = |mesh| {
        let front = Coverage::of(mesh, &grid, Some(&pane.frame), Faces::Both, &outer)?;
        let back = Coverage::of(mesh, &grid, Some(&pane.frame), Faces::Both, &inner)?;
        let side = Outside::Upper;
        let mut common = 0;
        let mut coincident = 0;
        let mut spaced = 0;
        for (&a, &b) in side.plane(&front).iter().zip(side.plane(&back)) {
            let gap = side.depth(a) - side.depth(b);
            if gap.is_finite() {
                common += 1;
                coincident += usize::from(gap.abs() <= grid.tolerance);
                spaced += usize::from(gap > grid.tolerance && gap <= grid.separation);
            }
        }
        Some((common, coincident, spaced))
    };
    let (before, coincident, _) = measure(pane.coarse)?;
    let (after, _, spaced) = measure(pane.fine)?;
    Some(
        coincident >= MIN_COMPARISONS
            && coincident * MIN_OVERLAP_DENOMINATOR >= before
            && after * MIN_OVERLAP_DENOMINATOR >= before
            && after == spaced,
    )
}
