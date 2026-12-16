// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Measures overlapping shell sections in the common frame of a rigid hull.

use p4kx_model::{Mesh, Transform};

use super::{Comparison, Coverage, Faces, Grid, Layout, WorldBox, world_box};

pub(in crate::build_shell) struct Section<'a> {
    pub(in crate::build_shell) coarse: &'a Mesh,
    pub(in crate::build_shell) fine: &'a Mesh,
    pub(in crate::build_shell) frame: Transform,
}

pub(in crate::build_shell) fn restored(
    panels: &[Section<'_>],
    paint: impl Fn(u16) -> bool,
    lining: impl Fn(u16) -> bool,
) -> Option<bool> {
    let points = panels.iter().flat_map(|panel| {
        panel
            .coarse
            .positions
            .iter()
            .chain(&panel.fine.positions)
            .map(|&point| world_box::transform_point(&panel.frame, point))
    });
    let grid = Grid::new(WorldBox::around(points)?, Layout::Lined);
    let coarse = panels.iter().map(|s| (s.coarse, Some(&s.frame)));
    let fine = panels.iter().map(|s| (s.fine, Some(&s.frame)));
    let before = Coverage::of_many(coarse.clone(), &grid, Faces::Both, &paint)?;
    let inner = Coverage::of_many(coarse, &grid, Faces::Both, &lining)?;
    let after = Coverage::of_many(fine.clone(), &grid, Faces::Both, &paint)?;
    let reference = Coverage::of_many(fine, &grid, Faces::Both, &lining)?;
    let mut views: [[Comparison; 2]; 3] = Default::default();
    let per_plane = before.planes.first()?.len().checked_mul(2)?;
    let (comparison, footprint) =
        grid.compare_depths(&before, &inner, &after, &reference, |index, a, b, moved| {
            // Each square projection stores alternating samples from opposite sides.
            if let Some(view) = views
                .get_mut(index / per_plane)
                .and_then(|v| v.get_mut(index % 2))
            {
                view.observe(a, b, &grid, moved);
            }
        });
    let views = views.as_flattened();
    Some(
        footprint.aligned()
            && comparison.improved()
            && views.iter().all(|v| v.exposed_after <= v.exposed_before)
            && views.iter().any(|v| v.restored(grid.layout)),
    )
}
