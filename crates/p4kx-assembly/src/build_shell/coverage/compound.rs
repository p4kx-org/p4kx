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

impl Section<'_> {
    pub(super) fn reference_bounds(&self, include: impl Fn(u16) -> bool) -> Option<WorldBox> {
        let mut bounds = None;
        for range in &self.fine.submeshes {
            if include(range.material_id) {
                for &index in self.fine.submesh_indices(range)? {
                    let point = *self.fine.positions.get(usize::try_from(index).ok()?)?;
                    WorldBox::grow(&mut bounds, world_box::transform_point(&self.frame, point));
                }
            }
        }
        bounds
    }

    pub(in crate::build_shell) const fn extra_vertices(&self) -> Option<usize> {
        self.fine
            .positions
            .len()
            .checked_sub(self.coarse.positions.len())
    }
}

struct Layers {
    grid: Grid,
    before: Coverage,
    inner: Coverage,
    after: Coverage,
    reference: Coverage,
}

fn bounds(panels: &[Section<'_>]) -> Option<WorldBox> {
    let points = panels.iter().flat_map(|panel| {
        panel
            .coarse
            .positions
            .iter()
            .chain(&panel.fine.positions)
            .map(|&point| world_box::transform_point(&panel.frame, point))
    });
    WorldBox::around(points)
}

fn capture(
    panels: &[Section<'_>],
    backing: &[Section<'_>],
    paint: impl Fn(u16) -> bool,
    lining: impl Fn(u16) -> bool,
    faces: Faces,
) -> Option<Layers> {
    let grid = Grid::new(bounds(panels)?, Layout::Lined);
    capture_on(grid, panels, backing, paint, lining, faces)
}

fn capture_on(
    grid: Grid,
    panels: &[Section<'_>],
    backing: &[Section<'_>],
    paint: impl Fn(u16) -> bool,
    lining: impl Fn(u16) -> bool,
    faces: Faces,
) -> Option<Layers> {
    let coarse = panels.iter().map(|s| (s.coarse, Some(&s.frame)));
    let fine = panels.iter().map(|s| (s.fine, Some(&s.frame)));
    let buried = backing.iter().map(|s| (s.coarse, Some(&s.frame)));
    let target = backing.iter().map(|s| (s.fine, Some(&s.frame)));
    let before = Coverage::of_many(coarse, &grid, faces, &paint)?;
    let inner = Coverage::of_many(buried, &grid, Faces::Both, &lining)?;
    let after = Coverage::of_many(fine, &grid, faces, &paint)?;
    let reference = Coverage::of_many(target, &grid, Faces::Both, &lining)?;
    Some(Layers {
        grid,
        before,
        inner,
        after,
        reference,
    })
}

#[derive(Clone, Copy)]
pub(in crate::build_shell) enum Projection {
    Top,
    TwoSidedTop,
    TopAndBottom,
}

#[derive(Default)]
struct Recovery {
    exposed_before: usize,
    exposed_after: usize,
    covered: usize,
    opened: usize,
}

impl Recovery {
    fn observe(&mut self, shell: f64, target: f64, inner: f64, reference: f64, grid: &Grid) {
        let before = inner - shell;
        let after = reference - target;
        let limit = grid.tolerance;
        self.exposed_before += usize::from(before > limit);
        self.exposed_after += usize::from(after > limit);
        // The new skin must actually cover the old lining, even if the lining itself moves.
        self.covered += usize::from(
            before > limit
                && after <= limit
                && target - inner > limit
                && target - inner <= grid.separation,
        );
        self.opened += usize::from(before < -limit && after > limit);
    }

    const fn restored(&self) -> bool {
        let gain = self.exposed_before.saturating_sub(self.exposed_after);
        self.covered >= super::MIN_COMPARISONS
            && gain * super::REQUIRED_REDUCTION >= self.exposed_before
            && self.opened * super::REQUIRED_REDUCTION <= self.covered
    }
}

pub(in crate::build_shell) fn decks(
    panels: &[Section<'_>],
    paint: impl Fn(u16) -> bool,
    lining: impl Fn(u16) -> bool,
    projection: Projection,
) -> Option<bool> {
    let faces = match projection {
        Projection::TwoSidedTop => Faces::Both,
        Projection::Top | Projection::TopAndBottom => Faces::Front,
    };
    let Layers {
        grid,
        before,
        inner,
        after,
        reference,
    } = capture(panels, panels, paint, lining, faces)?;
    let mut top = Recovery::default();
    let mut bottom = Recovery::default();
    let mut footprint = super::Footprint::default();
    let shell = before.planes.first()?.iter().zip(after.planes.first()?);
    let damage = inner.planes.first()?.iter().zip(reference.planes.first()?);
    for ((a, b), (c, d)) in shell.zip(damage) {
        let rays = a.iter().zip(b).zip(c.iter().zip(d));
        for (view, ((&old, &new), (&lining, &target))) in
            [&mut top, &mut bottom].into_iter().zip(rays)
        {
            footprint.observe(old, new, (old - new).abs() > 2.0 * grid.separation);
            view.observe(old, new, lining, target, &grid);
        }
    }
    let underside = match projection {
        Projection::TopAndBottom => bottom.restored(),
        Projection::Top | Projection::TwoSidedTop => bottom.exposed_after <= bottom.exposed_before,
    };
    Some(footprint.aligned() && top.restored() && underside)
}

pub(in crate::build_shell) fn restored(
    panels: &[Section<'_>],
    paint: impl Fn(u16) -> bool,
    lining: impl Fn(u16) -> bool,
) -> Option<bool> {
    let Layers {
        grid,
        before,
        inner,
        after,
        reference,
    } = capture(panels, panels, paint, lining, Faces::Both)?;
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

#[derive(Clone, Copy)]
pub(in crate::build_shell) enum Outside {
    Upper,
    Lower,
    Left,
    Right,
}

impl Outside {
    pub(super) fn plane(self, coverage: &Coverage) -> &[super::Depth] {
        let [xy, yz, _] = &coverage.planes;
        match self {
            Self::Upper | Self::Lower => xy,
            Self::Left | Self::Right => yz,
        }
    }

    pub(super) const fn depth(self, [positive, negative]: super::Depth) -> f64 {
        match self {
            Self::Upper | Self::Right => positive,
            Self::Lower | Self::Left => negative,
        }
    }
}

impl Layers {
    fn rays(&self, side: Outside) -> impl Iterator<Item = [f64; 4]> {
        let shell = side.plane(&self.before).iter().zip(side.plane(&self.after));
        let backing = side
            .plane(&self.inner)
            .iter()
            .zip(side.plane(&self.reference));
        shell
            .zip(backing)
            .map(move |((a, b), (c, d))| [a, b, c, d].map(|&pair| side.depth(pair)))
    }
}

/// Checks a missing insert against the outline of its skin and exposed backing together.
pub(in crate::build_shell) fn covered_gap(
    panel: Section<'_>,
    paint: impl Fn(u16) -> bool,
    lining: impl Fn(u16) -> bool,
) -> Option<bool> {
    let panels = &[panel];
    let layers = capture(panels, panels, paint, lining, Faces::Both)?;
    let mut outline = super::Footprint::default();
    let mut recovery = Recovery::default();
    let grid = &layers.grid;
    for [paint, restored, lining, reference] in layers.rays(Outside::Upper) {
        let old = paint.max(lining);
        let new = restored.max(reference);
        outline.observe(old, new, (old - new).abs() > 2.0 * grid.separation);
        recovery.observe(paint, restored, lining, reference, grid);
    }
    Some(outline.aligned() && recovery.restored())
}

/// Tests only the exposed side of a rigid skin whose reverse faces the hull.
pub(in crate::build_shell) fn outward(
    panels: &[Section<'_>],
    paint: impl Fn(u16) -> bool,
    lining: impl Fn(u16) -> bool,
    outside: Outside,
) -> Option<bool> {
    let layers = capture(panels, panels, paint, lining, Faces::Both)?;
    Some(recovered(&layers, outside))
}

/// Samples a narrow joint where either panel can cover the other's lining.
pub(in crate::build_shell) fn upper_seam(
    panels: &[Section<'_>; 2],
    paint: impl Fn(u16) -> bool,
    lining: impl Fn(u16) -> bool,
) -> Option<bool> {
    let grid = Grid::with_resolution(
        bounds(panels)?,
        Layout::Lined,
        2 * super::COMBINED_RESOLUTION,
    );
    let layers = capture_on(grid, panels, panels, paint, lining, Faces::Both)?;
    Some(recovered(&layers, Outside::Upper))
}

/// Measures an individual panel against a lining shared with the rest of the hull.
pub(in crate::build_shell) fn backed(
    pair: &[Section<'_>; 2],
    paint: impl Fn(u16) -> bool,
    lining: impl Fn(u16) -> bool,
    outside: Outside,
) -> Option<bool> {
    Some(recovered(&supported(pair, paint, lining)?, outside))
}

fn supported(
    [panel, backing]: &[Section<'_>; 2],
    paint: impl Fn(u16) -> bool,
    lining: impl Fn(u16) -> bool,
) -> Option<Layers> {
    capture(
        std::slice::from_ref(panel),
        std::slice::from_ref(backing),
        paint,
        lining,
        Faces::Both,
    )
}

/// Requires the same continuous panel to cover the lining on both sides.
pub(in crate::build_shell) fn flanks(
    pair: &[Section<'_>; 2],
    paint: impl Fn(u16) -> bool,
    lining: impl Fn(u16) -> bool,
) -> Option<bool> {
    let layers = supported(pair, paint, lining)?;
    Some(
        [Outside::Left, Outside::Right]
            .into_iter()
            .all(|side| recovered(&layers, side)),
    )
}

/// Counts exposed lining on one panel where a neighbouring skin overlaps it.
pub(in crate::build_shell) fn overlapped(
    pair: [Section<'_>; 2],
    neighbour: Section<'_>,
    paint: impl Fn(u16) -> bool,
    lining: impl Fn(u16) -> bool,
    outside: Outside,
) -> Option<bool> {
    let [panel, backing] = pair;
    // Sample thin seams at half the usual pitch within the supported panel.
    let bounds = panel.reference_bounds(&paint)?;
    let grid = Grid::with_resolution(bounds, Layout::Lined, 2 * super::COMBINED_RESOLUTION);
    let layers = capture_on(
        grid,
        &[panel, neighbour],
        &[backing],
        paint,
        lining,
        Faces::Both,
    )?;
    Some(recovered(&layers, outside))
}

/// Requires both matching panels to account for half the sample budget each.
pub(in crate::build_shell) fn paired(
    pair: &[[Section<'_>; 2]; 2],
    paint: impl Fn(u16) -> bool,
    lining: impl Fn(u16) -> bool,
    directions: [Outside; 2],
) -> Option<bool> {
    for (parts, outside) in pair.iter().zip(directions) {
        let layers = supported(parts, &paint, &lining)?;
        let samples = recovered_samples(&layers, outside);
        if samples < super::MIN_COMPARISONS.div_ceil(pair.len()) {
            return Some(false);
        }
    }
    Some(true)
}

fn recovered(layers: &Layers, outside: Outside) -> bool {
    recovered_samples(layers, outside) >= super::MIN_COMPARISONS
}

fn recovered_samples(layers: &Layers, outside: Outside) -> usize {
    let grid = &layers.grid;
    let mut footprint = super::Footprint::default();
    let mut recovery = Recovery::default();
    let mut reversed = 0;
    for [old, new, base, target] in layers.rays(outside) {
        let moved = (old - new).abs() > 2.0 * grid.separation;
        footprint.observe(old, new, moved);
        recovery.observe(old, new, base, target, grid);
        // A folding cover can also recover by recessing the backing beneath a stationary skin.
        let was = base - old;
        let now = new - target;
        if !moved
            && was > grid.tolerance
            && now > grid.tolerance
            && was <= grid.separation
            && now <= grid.separation
        {
            reversed += 1;
        }
    }
    let healed = recovery.covered.max(reversed);
    if footprint.aligned()
        && recovery.exposed_after < recovery.exposed_before
        && recovery.opened * super::MIN_OVERLAP_DENOMINATOR <= healed
    {
        healed
    } else {
        0
    }
}
