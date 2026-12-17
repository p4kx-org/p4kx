// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Separate triangle islands in a reduced room mesh.

use std::collections::HashSet;

use p4kx_model::{Mesh, Submesh};

use crate::world_box::{HULL_SLACK, WorldBox};

const ROUNDING_METRES: f32 = 0.01;

pub(super) fn split(mesh: &Mesh) -> bool {
    mesh.influences.is_none()
        && WorldBox::around(mesh.positions.iter().copied()).is_some_and(|bounds| {
            bounds
                .min()
                .into_iter()
                .zip(bounds.max())
                .enumerate()
                .any(|(axis, (lo, hi))| two_clusters(&mesh.positions, axis, lo, hi))
        })
}

// A gap wider than either cluster contains the midpoint of the total range.
fn two_clusters(positions: &[[f32; 3]], axis: usize, lo: f32, hi: f32) -> bool {
    if hi - lo <= HULL_SLACK {
        return false;
    }
    let middle = lo.midpoint(hi);
    let mut left = lo;
    let mut right = hi;
    for position in positions {
        let Some(&x) = position.get(axis) else {
            return false;
        };
        if x < middle {
            left = left.max(x);
        } else {
            right = right.min(x);
        }
        let gap = right - left;
        if gap <= HULL_SLACK || gap <= (left - lo).max(hi - right) {
            return false;
        }
    }
    left > lo || right < hi
}

pub(super) fn separated(
    mesh: &Mesh,
    reference: &Mesh,
    protrudes: impl Fn([f32; 3]) -> bool,
    visible: impl Fn(u16) -> bool,
) -> bool {
    let Some(bounds) = WorldBox::around(reference.positions.iter().copied()) else {
        return false;
    };
    bounds
        .min()
        .into_iter()
        .zip(bounds.max())
        .enumerate()
        .any(|(axis, (lo, hi))| {
            match classify(&mesh.positions, &mesh.indices, axis, lo, hi, &protrudes) {
                Some(Gap::BeyondHull) => true,
                Some(Gap::Internal) => visible_island(mesh, reference, axis, lo, hi, &visible),
                None => false,
            }
        })
}

fn visible_island(
    mesh: &Mesh,
    reference: &Mesh,
    axis: usize,
    lo: f32,
    hi: f32,
    visible: impl Fn(u16) -> bool,
) -> bool {
    let remote = |x: f32| (lo - x).max(x - hi) > ROUNDING_METRES;
    let mut min = f32::INFINITY;
    let mut max = f32::NEG_INFINITY;
    let mut local = false;
    for position in &mesh.positions {
        let Some(&x) = position.get(axis) else {
            return false;
        };
        min = min.min(x);
        max = max.max(x);
        local |= !remote(x);
    }
    if !local || !two_clusters(&mesh.positions, axis, min, max) {
        return false;
    }
    let detached = |p: &[f32; 3]| p.get(axis).is_some_and(|&x| remote(x));
    mesh.submeshes.iter().any(|part| {
        let slot = part.material_id;
        let mut anchors = HashSet::new();
        for index in indices(mesh, part) {
            if mesh.positions.get(index).is_some_and(detached)
                && let Some(uv) = mesh.uvs.get(index).copied().and_then(uv_key)
            {
                anchors.insert(uv);
            }
        }
        if anchors.len() < MIN_ANCHORS || !visible(slot) {
            return false;
        }
        let local = part_indices(mesh, slot)
            .filter(|&i| mesh.positions.get(i).is_some_and(|p| !detached(p)))
            .filter_map(|i| mesh.uvs.get(i));
        let base = part_indices(reference, slot).filter_map(|i| reference.uvs.get(i));
        matches_patch(&anchors, base) || matches_patch(&anchors, local)
    })
}

// Require three distinct UV pairs in one material slot.
const MIN_ANCHORS: usize = 3;

fn part_indices(mesh: &Mesh, slot: u16) -> impl Iterator<Item = usize> {
    mesh.submeshes
        .iter()
        .filter(move |s| s.material_id == slot)
        .flat_map(|s| indices(mesh, s))
}

fn indices<'a>(mesh: &'a Mesh, part: &Submesh) -> impl Iterator<Item = usize> + 'a {
    let end = part.first_index.saturating_add(part.index_count);
    mesh.indices
        .get(part.first_index..end)
        .unwrap_or_default()
        .iter()
        .map(|&i| i as usize)
}

fn uv_key(uv: [f32; 2]) -> Option<[u32; 2]> {
    uv.iter()
        .all(|x| x.is_finite())
        .then(|| uv.map(f32::to_bits))
}

fn matches_patch<'a>(
    anchors: &HashSet<[u32; 2]>,
    points: impl Iterator<Item = &'a [f32; 2]>,
) -> bool {
    let mut matched = HashSet::new();
    points
        .copied()
        .filter_map(uv_key)
        .any(|uv| anchors.contains(&uv) && matched.insert(uv) && matched.len() >= MIN_ANCHORS)
}

#[derive(Debug, PartialEq, Eq)]
enum Gap {
    Internal,
    BeyondHull,
}

// A detached component must clear the full width of its original node on one axis.
// Reject even a single triangle bridging the gap.
fn classify(
    positions: &[[f32; 3]],
    indices: &[u32],
    axis: usize,
    lo: f32,
    hi: f32,
    protrudes: impl Fn([f32; 3]) -> bool,
) -> Option<Gap> {
    let width = (hi - lo).max(HULL_SLACK);
    let mut gap = None;
    let (triangles, remainder) = indices.as_chunks::<3>();
    if !remainder.is_empty() {
        return None;
    }
    for triangle in triangles {
        let mut side = None;
        for &index in triangle {
            let &point = positions.get(index as usize)?;
            let &x = point.get(axis)?;
            let distance = (lo - x).max(x - hi);
            if !x.is_finite() || (distance > ROUNDING_METRES && distance <= width) {
                return None;
            }
            let here = (x < lo - width, x > hi + width);
            if side.replace(here).is_some_and(|prior| prior != here) {
                return None;
            }
            if distance > width && gap != Some(Gap::BeyondHull) {
                gap = Some(if protrudes(point) {
                    Gap::BeyondHull
                } else {
                    Gap::Internal
                });
            }
        }
    }
    gap
}

#[cfg(test)]
mod tests {
    use super::{Gap, classify, matches_patch, two_clusters, uv_key};

    #[test]
    fn unrelated_or_repeated_uvs_do_not_identify_a_surface() {
        let points = [[0., 0.], [1., 0.], [0., 1.]];
        let anchors = points.iter().copied().filter_map(uv_key).collect();
        assert!(matches_patch(&anchors, points.iter()));
        assert!(!matches_patch(
            &anchors,
            [[0., 0.], [1., 0.], [0., 0.], [2., 2.]].iter()
        ));
        assert!(uv_key([f32::INFINITY, 0.]).is_none());
    }

    #[test]
    fn only_a_gap_larger_than_both_clusters_is_a_candidate() {
        let points = |xs: [f32; 4]| xs.map(|x| [x, 0., 0.]);
        assert!(two_clusters(&points([0., 1., 4., 5.]), 0, 0., 5.));
        assert!(!two_clusters(&points([0., 2., 4., 5.]), 0, 0., 5.));
        assert!(!two_clusters(&points([0., 1., 3., 5.]), 0, 0., 5.));
    }

    #[test]
    fn only_a_separate_component_beyond_the_full_span_is_remote() {
        let points = [
            [0., 0., 0.],
            [1., 0., 0.],
            [2., 1., 0.],
            [-3., 0., 0.],
            [-4., 0., 0.],
            [-4., 1., 0.],
        ];
        let separate = [0, 1, 2, 3, 4, 5];
        assert_eq!(
            classify(&points, &separate, 0, 0., 2., |_| true),
            Some(Gap::BeyondHull)
        );
        assert_eq!(
            classify(&points, &separate, 0, 0., 2., |p| p[0] > 1.),
            Some(Gap::Internal)
        );
        assert!(classify(&points, &[0, 1, 2], 0, 0., 2., |_| true).is_none());
        assert!(classify(&points, &separate, 1, 0., 1., |_| true).is_none());
        assert!(classify(&points, &[0, 1, 2, 2, 3, 4, 3, 4, 5], 0, 0., 2., |_| true).is_none());
        assert!(classify(&points, &separate, 0, 0., 3., |_| true).is_none());
    }

    #[test]
    fn a_thin_surface_needs_more_than_rounding_or_hull_slack() {
        let tri = [0, 1, 2];
        for offset in [0.005, 0.1, 0.99] {
            assert!(classify(&[[offset, 0., 0.]; 3], &tri, 0, 0., 0., |_| true).is_none());
        }
        assert_eq!(
            classify(&[[2., 0., 0.]; 3], &tri, 0, 0., 0., |_| true),
            Some(Gap::BeyondHull)
        );
    }
}
