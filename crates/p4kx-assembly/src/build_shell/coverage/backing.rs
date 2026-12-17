// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Tests whether an inner skin covers exposed paint backs without replacing the outer finish.

use p4kx_model::{Mesh, Transform};

use super::{Coverage, Faces, Footprint, Grid, Layout, WorldBox, world_box};

const MAX_OVERHANG_FRACTION: f32 = 0.25;

#[derive(Default)]
struct Backing {
    footprint: Footprint,
    backs: usize,
    projected: usize,
    nearby: usize,
    fronts: usize,
    protruding: usize,
}

impl Backing {
    fn observe(&mut self, current: [f64; 2], fine: [f64; 2], lining: [f64; 2], grid: &Grid) {
        let [before, front] = current;
        let [after, face] = fine;
        let [first, last] = lining;
        let moved = (before - after).abs() > grid.separation;
        self.footprint.observe(before, after, moved);
        if !after.is_finite() {
            return;
        }
        // A two-sided paint hit ahead of every forward-facing triangle is a back face.
        if after - face <= grid.tolerance {
            self.fronts += 1;
            self.protruding += usize::from(first - after > grid.tolerance);
        } else if before.is_finite() && !moved && before - front > grid.tolerance {
            self.backs += 1;
            let outer = before.max(after);
            if first - outer > grid.tolerance {
                self.projected += 1;
                // A ray can meet the far wall of the same cavity before the local backing.
                let nearest = if last - outer > grid.tolerance {
                    last
                } else {
                    first
                };
                self.nearby += usize::from(nearest - before.min(after) <= grid.separation);
            }
        }
    }

    fn supported(&self) -> bool {
        self.footprint.aligned()
            && self.nearby >= super::MIN_COMPARISONS
            && self.fronts >= super::MIN_COMPARISONS
            && self.protruding * super::FINE_FRACTION <= self.fronts
            && (self.backs - self.projected) * super::MAX_AREA_LOSS_DENOMINATOR <= self.backs
            && (self.projected - self.nearby) * super::MAX_AREA_LOSS_DENOMINATOR <= self.projected
    }
}

/// Checks lining coverage and clearance on the proposed panel against the reference panel.
pub(in crate::build_shell) fn restored(
    original: &Mesh,
    proposed: &Mesh,
    lining: &Mesh,
    frame: &Transform,
    paint: impl Fn(u16) -> bool,
) -> Option<bool> {
    let points = original
        .positions
        .iter()
        .chain(&proposed.positions)
        .copied();
    let bounds = WorldBox::around(points)?;
    let span = bounds
        .max()
        .into_iter()
        .zip(bounds.min())
        .map(|(high, low)| high - low)
        .fold(0., f32::max);
    let placed = lining
        .positions
        .iter()
        .map(|&point| world_box::transform_point(frame, point));
    if WorldBox::around(placed)?.overshoot(&bounds) > span * MAX_OVERHANG_FRACTION {
        return Some(false);
    }
    let grid = Grid::new(bounds, Layout::Lined);
    let coat = |mesh, sides| Coverage::of(mesh, &grid, None, sides, &paint);
    let before = coat(original, Faces::Both)?;
    let front = coat(original, Faces::Front)?;
    let after = coat(proposed, Faces::Both)?;
    let face = coat(proposed, Faces::Front)?;
    let inner = Coverage::of(lining, &grid, Some(frame), Faces::Both, &|_| true)?;
    let current = before.depths().zip(front.depths());
    let reference = after.depths().zip(face.depths());
    let mut support = Backing::default();
    // Both endpoints must use the sign of the ray being tested.
    let ends = inner
        .planes
        .iter()
        .flatten()
        .flat_map(|&[high, low]| [[high, -low], [low, -high]]);
    let rays = current.zip(reference).zip(ends);
    for ((selected, original), depth) in rays {
        support.observe(selected.into(), original.into(), depth, &grid);
    }
    Some(support.supported())
}
