// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Compares the visible depth of an inner surface against its shell at two detail levels.

use std::ops::Range;

use p4kx_model::{Mesh, Transform};

use crate::world_box::{self, WorldBox};

pub(super) mod side;
#[cfg(test)]
mod tests;
pub(super) mod upper;

const MIN_COMPARISONS: usize = 64;
const PAIR_RESOLUTION: u16 = 16;
const COMBINED_RESOLUTION: u16 = 64;
const MAX_AREA_LOSS_DENOMINATOR: usize = 4;
const MIN_OVERLAP_DENOMINATOR: usize = 2;
const PAIR_FRACTION: usize = 8;
const COMBINED_FRACTION: usize = 10;
const FINE_FRACTION: usize = 16;
const REQUIRED_REDUCTION: usize = 4;
const MIN_SEPARATION_METRES: f64 = 0.001;
const RELATIVE_SEPARATION: f64 = 1.0e-4;
const ROUNDING_MARGIN: f64 = 8.0 * f32::EPSILON as f64;

type Point = [f64; 3];
type Depth = [f64; 2];

struct Coverage {
    planes: [Vec<Depth>; 3],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layout {
    Pair,
    Combined,
    Lined,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Faces {
    Front,
    Both,
}

struct Grid {
    axes: [Vec<f64>; 3],
    layout: Layout,
    tolerance: f64,
    separation: f64,
}

#[derive(Default)]
struct Comparison {
    rays: usize,
    exposed_before: usize,
    exposed_after: usize,
    coarse: usize,
    fine: usize,
}

impl Grid {
    fn new(bounds: WorldBox, layout: Layout) -> Self {
        let resolution = match layout {
            Layout::Pair => PAIR_RESOLUTION,
            Layout::Combined | Layout::Lined => COMBINED_RESOLUTION,
        };
        let [min_x, min_y, min_z] = bounds.min().map(f64::from);
        let [max_x, max_y, max_z] = bounds.max().map(f64::from);
        let mut tolerance = MIN_SEPARATION_METRES;
        let mut pitch = 0.0_f64;
        let axes = [(min_x, max_x), (min_y, max_y), (min_z, max_z)].map(|(low, high)| {
            let span = high - low;
            tolerance = tolerance
                .max(RELATIVE_SEPARATION * span)
                .max(ROUNDING_MARGIN * low.abs().max(high.abs()));
            let step = span / f64::from(resolution);
            pitch = pitch.max(step);
            (0..resolution)
                .map(|i| step.mul_add(f64::from(i) + 0.5, low))
                .collect()
        });
        // A combined mesh can contain unrelated panels. Only compare layers within half a cell.
        let separation = match layout {
            Layout::Pair => f64::INFINITY,
            Layout::Combined => pitch / 2.0,
            // One rigid panel has no neighbouring inserts. Compare within one coarse grid cell.
            Layout::Lined => pitch * f64::from(COMBINED_RESOLUTION / PAIR_RESOLUTION),
        };
        Self {
            axes,
            layout,
            tolerance,
            separation,
        }
    }

    fn compare<'a>(
        &self,
        coarse: [&Mesh; 2],
        fine: [&Mesh; 2],
        transform: Option<&Transform>,
        children: impl Iterator<Item = (&'a Mesh, &'a Transform)>,
        paint: impl Fn(u16) -> bool,
        damage: impl Fn(u16) -> bool,
    ) -> bool {
        let (shell_faces, lining_faces) = match self.layout {
            Layout::Pair => (Faces::Both, Faces::Both),
            Layout::Combined => (Faces::Front, Faces::Front),
            Layout::Lined => (Faces::Front, Faces::Both),
        };
        let capture = |[outer, inner]: [&Mesh; 2]| {
            Some((
                Coverage::of(outer, self, None, shell_faces, &paint)?,
                Coverage::of(inner, self, transform, lining_faces, &damage)?,
            ))
        };
        let Some((outer, inner)) = capture(coarse) else {
            return false;
        };
        let Some((reference, lining)) = capture(fine) else {
            return false;
        };
        let shell = outer.depths().zip(reference.depths());
        let rays = outer.gaps(&inner).zip(reference.gaps(&lining));
        let mut comparison = Comparison::default();
        let mut footprint = Footprint::default();
        for ((before, after), (a, b)) in rays.zip(shell) {
            let moved = (a - b).abs() > 2.0 * self.separation;
            footprint.observe(a, b, moved);
            comparison.observe(before, after, self, moved);
        }
        if self.layout == Layout::Pair {
            return comparison.restored(self.layout);
        }
        if !comparison.restored(self.layout) || !footprint.aligned() {
            return false;
        }
        if self.layout == Layout::Lined {
            return true;
        }
        // Separate inserts stay at the selected level and share the same depth buffer.
        let (mut current, mut proposed) = (inner, lining);
        for (mesh, frame) in children {
            let Some(child) = Coverage::of(mesh, self, Some(frame), lining_faces, &damage) else {
                return false;
            };
            current.merge(&child);
            proposed.merge(&child);
        }
        let exposed = |shell: &Coverage, insert: &Coverage| {
            shell
                .gaps(insert)
                .filter(|&gap| gap > self.tolerance)
                .count()
        };
        exposed(&reference, &proposed) < exposed(&outer, &current)
    }
}

/// Compares a separate insert in its parent shell's coordinate frame.
pub(super) fn restored(
    coarse: [&Mesh; 2],
    fine: [&Mesh; 2],
    inner_to_outer: &Transform,
    paint: impl Fn(u16) -> bool,
    damage: impl Fn(u16) -> bool,
) -> bool {
    let outer = coarse[0].positions.iter().chain(&fine[0].positions);
    let inner = coarse[1]
        .positions
        .iter()
        .chain(&fine[1].positions)
        .map(|&point| world_box::transform_point(inner_to_outer, point));
    let Some(bounds) = WorldBox::around(outer.copied().chain(inner)) else {
        return false;
    };
    Grid::new(bounds, Layout::Pair).compare(
        coarse,
        fine,
        Some(inner_to_outer),
        std::iter::empty(),
        paint,
        damage,
    )
}

/// Tests whether the back of a two-sided lining breaks through the outer paint.
pub(super) fn lined(coarse: &Mesh, fine: &Mesh, paint: u16, lining: u16) -> bool {
    let points = coarse.positions.iter().chain(&fine.positions).copied();
    let Some(bounds) = WorldBox::around(points) else {
        return false;
    };
    Grid::new(bounds, Layout::Lined).compare(
        [coarse; 2],
        [fine; 2],
        None,
        std::iter::empty(),
        |id| id == paint,
        |id| id == lining,
    )
}

/// Checks for a reversal of the two outer-facing layers of one rigid mesh.
pub(super) fn enclosed<'a>(
    coarse: &Mesh,
    fine: &Mesh,
    children: impl Iterator<Item = (&'a Mesh, &'a Transform)>,
    paint: impl Fn(u16) -> bool,
    damage: impl Fn(u16) -> bool,
) -> bool {
    let points = coarse.positions.iter().chain(&fine.positions).copied();
    let Some(bounds) = WorldBox::around(points) else {
        return false;
    };
    Grid::new(bounds, Layout::Combined).compare(
        [coarse; 2],
        [fine; 2],
        None,
        children,
        paint,
        damage,
    )
}

#[derive(Default)]
struct Footprint {
    original: usize,
    proposed: usize,
    aligned: usize,
}

impl Footprint {
    fn observe(&mut self, before: f64, after: f64, moved: bool) {
        self.original += usize::from(before.is_finite());
        self.proposed += usize::from(after.is_finite());
        self.aligned += usize::from(before.is_finite() && after.is_finite() && !moved);
    }

    fn aligned(&self) -> bool {
        self.original.saturating_sub(self.proposed) * MAX_AREA_LOSS_DENOMINATOR <= self.original
            && self.aligned * MIN_OVERLAP_DENOMINATOR >= self.original.max(self.proposed)
    }
}

impl Comparison {
    fn observe(&mut self, before: f64, after: f64, grid: &Grid, moved: bool) {
        let tolerance = grid.tolerance;
        // A missing shell gives a positive infinite gap. Count it even outside the common rays.
        self.exposed_before += usize::from(before > tolerance);
        self.exposed_after += usize::from(after > tolerance);
        if !moved
            && before.is_finite()
            && after.is_finite()
            && before.abs() <= grid.separation
            && after.abs() <= grid.separation
            && before.abs() > tolerance
            && after.abs() > tolerance
        {
            self.rays += 1;
            self.coarse += usize::from(before > 0.0);
            self.fine += usize::from(after > 0.0);
        }
    }

    const fn restored(&self, layout: Layout) -> bool {
        let coarse_fraction = match layout {
            Layout::Pair => PAIR_FRACTION,
            Layout::Combined | Layout::Lined => COMBINED_FRACTION,
        };
        self.exposed_after < self.exposed_before
            && self.rays >= MIN_COMPARISONS
            && self.coarse * coarse_fraction >= self.rays
            && self.fine * FINE_FRACTION <= self.rays
            && self.fine * REQUIRED_REDUCTION <= self.coarse
    }
}

impl Coverage {
    fn of(
        mesh: &Mesh,
        grid: &Grid,
        transform: Option<&Transform>,
        faces: Faces,
        include: &impl Fn(u16) -> bool,
    ) -> Option<Self> {
        let vertex = |index: u32| {
            let &point = mesh.positions.get(index as usize)?;
            let placed = transform.map_or(point, |frame| world_box::transform_point(frame, point));
            placed
                .iter()
                .all(|v| v.is_finite())
                .then_some(placed.map(f64::from))
        };
        let [x, y, z] = &grid.axes;
        let mut planes = std::array::from_fn(|_| vec![[f64::NEG_INFINITY; 2]; x.len() * y.len()]);
        let [xy, yz, zx] = &mut planes;
        for submesh in &mesh.submeshes {
            if !include(submesh.material_id) {
                continue;
            }
            let (triangles, trailing) = mesh.submesh_indices(submesh)?.as_chunks::<3>();
            if !trailing.is_empty() {
                return None;
            }
            for &[first, second, third] in triangles {
                let points = [vertex(first)?, vertex(second)?, vertex(third)?];
                rasterize(faces, xy, x, y, points);
                rasterize(faces, yz, y, z, points.map(|[x, y, z]| [y, z, x]));
                rasterize(faces, zx, z, x, points.map(|[x, y, z]| [z, x, y]));
            }
        }
        Some(Self { planes })
    }

    fn merge(&mut self, other: &Self) {
        let depths = self
            .planes
            .iter_mut()
            .flat_map(|plane| plane.as_flattened_mut());
        for (depth, candidate) in depths.zip(other.depths()) {
            *depth = depth.max(candidate);
        }
    }

    fn depths(&self) -> impl Iterator<Item = f64> {
        self.planes
            .iter()
            .flat_map(|plane| plane.as_flattened())
            .copied()
    }

    fn gaps(&self, inner: &Self) -> impl Iterator<Item = f64> {
        self.depths()
            .zip(inner.depths())
            .map(|(shell, lining)| lining - shell)
    }
}

fn extent(line: &[f64], [a, b, c]: Point) -> Range<usize> {
    let low = a.min(b).min(c);
    let high = a.max(b).max(c);
    line.partition_point(|&p| p < low)..line.partition_point(|&p| p <= high)
}

fn rasterize(
    faces: Faces,
    plane: &mut [Depth],
    x: &[f64],
    y: &[f64],
    [[ax, ay, az], [bx, by, bz], [cx, cy, cz]]: [Point; 3],
) {
    let (ux, uy) = (bx - ax, by - ay);
    let (vx, vy) = (cx - ax, cy - ay);
    let area = ux.mul_add(vy, -uy * vx);
    if area.abs() <= f64::EPSILON * ux.abs().mul_add(vy.abs(), uy.abs() * vx.abs()) {
        return;
    }
    let columns = extent(x, [ax, bx, cx]);
    if columns.is_empty() {
        return;
    }
    let rows = extent(y, [ay, by, cy]);
    let samples = y
        .iter()
        .zip(plane.chunks_exact_mut(x.len()))
        .skip(rows.start)
        .take(rows.len());
    for (&py, row) in samples {
        let dy = py - ay;
        let pixels = x.iter().zip(row).skip(columns.start).take(columns.len());
        for (&px, [front, back]) in pixels {
            let dx = px - ax;
            let u = dx.mul_add(vy, -dy * vx) / area;
            let v = ux.mul_add(dy, -uy * dx) / area;
            if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
                let depth = u.mul_add(bz - az, v.mul_add(cz - az, az));
                // The cyclic projections preserve winding. A positive area faces the high end of the axis.
                if faces == Faces::Both || area > 0.0 {
                    *front = front.max(depth);
                }
                if faces == Faces::Both || area < 0.0 {
                    *back = back.max(-depth);
                }
            }
        }
    }
}
