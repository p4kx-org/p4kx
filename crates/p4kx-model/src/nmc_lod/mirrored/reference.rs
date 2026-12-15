// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Matching independently simplified nodes through mirrored frames and UV correspondences.

use super::super::{
    BOUNDS_EPSILON, Bounds, NmcFrame, ROTATION_EPSILON, Transform, is_proper_rigid, point,
};
use super::{
    MIRRORS, Point, Sample, VERTEX_EPSILON, alignment, mirror, reflected, squared, subtract,
};

fn placement(frame: NmcFrame<'_>) -> Transform {
    Transform {
        rows: frame
            .companion_matrix_bits()
            .map(|row| row.map(f32::from_bits)),
    }
}

// Reflect in model space, then account for the two local bases having different orientations.
fn matches(source: Transform, peer: Transform, world: Point, local: Point) -> bool {
    source.rows.into_iter().zip(peer.rows).zip(world).all(
        |(([x, y, z, offset], [ex, ey, ez, other]), sign)| {
            sign.mul_add(-other, offset).abs() <= VERTEX_EPSILON
                && [x, y, z]
                    .into_iter()
                    .zip(mirror([ex, ey, ez], local))
                    .all(|(left, right)| sign.mul_add(-right, left).abs() <= ROTATION_EPSILON)
        },
    )
}

fn mirrored_axis(
    source: NmcFrame<'_>,
    peer: NmcFrame<'_>,
    target: &Bounds,
    reference: &Bounds,
) -> Option<Point> {
    let source = placement(source);
    let peer = placement(peer);
    if !is_proper_rigid(peer) {
        return None;
    }
    let mut candidates = MIRRORS.into_iter().chain([[-1.; 3]]).filter(|&local| {
        target.matches_faces(&reflected(reference, local))
            && MIRRORS.into_iter().any(|world| {
                source
                    .rows
                    .iter()
                    .zip(world)
                    .any(|([_, _, _, offset], sign)| sign < 0. && offset.abs() > VERTEX_EPSILON)
                    && matches(source, peer, world, local)
            })
    });
    let local = candidates.next()?;
    candidates.next().is_none().then_some(local)
}

pub(super) enum Relation {
    Mirrored(Point),
    Translated { axis: Point, shift: Point },
}

impl Relation {
    fn reflect(&self, vertex: Point) -> Point {
        match *self {
            Self::Mirrored(axis) => mirror(vertex, axis),
            Self::Translated {
                axis,
                shift: [dx, dy, dz],
            } => {
                let [x, y, z] = mirror(vertex, axis);
                [x + dx, y + dy, z + dz]
            }
        }
    }

    fn transform(&self, pairs: &[(Point, Point)]) -> Option<Transform> {
        match self {
            Self::Mirrored(_) => alignment(pairs, BOUNDS_EPSILON),
            Self::Translated { .. } => {
                let &(source, target) = pairs.first()?;
                let mut transform = Transform::IDENTITY;
                for ([_, _, _, offset], shift) in
                    transform.rows.iter_mut().zip(subtract(target, source))
                {
                    *offset = shift;
                }
                Some(transform)
            }
        }
    }
}

fn local(frame: NmcFrame<'_>) -> Transform {
    Transform {
        rows: frame.local_matrix_bits().map(|row| row.map(f32::from_bits)),
    }
}

fn translation_axis(target: &Bounds, reference: &Bounds) -> Option<Relation> {
    if !target.disjoint(reference, BOUNDS_EPSILON) {
        return None;
    }
    let mut candidates = MIRRORS.into_iter().filter_map(|axis| {
        let opposite = reflected(reference, axis);
        let shift = subtract(target.min, opposite.min);
        let delta = subtract(target.max, opposite.max);
        let valid = shift
            .into_iter()
            .zip(delta)
            .zip(axis)
            .all(|((lower, upper), sign)| {
                (lower - upper).abs() <= VERTEX_EPSILON
                    && (sign < 0. || lower.abs() <= VERTEX_EPSILON)
            });
        valid.then_some(Relation::Translated { axis, shift })
    });
    let candidate = candidates.next()?;
    candidates.next().is_none().then_some(candidate)
}

pub(super) fn relation(
    source: NmcFrame<'_>,
    peer: NmcFrame<'_>,
    target: &Bounds,
    reference: &Bounds,
    equal_triangles: bool,
) -> Option<Relation> {
    if let Some(axis) = mirrored_axis(source, peer, target, reference) {
        return Some(Relation::Mirrored(axis));
    }
    // With equal local frames, opposite faces separated along one box axis allow translation only.
    let same_rotation = placement(source)
        .rows
        .into_iter()
        .zip(placement(peer).rows)
        .all(|([x, y, z, _], [ex, ey, ez, _])| {
            squared(subtract([x, y, z], [ex, ey, ez])) <= ROTATION_EPSILON.powi(2)
        });
    if equal_triangles && same_rotation && matches(local(source), local(peer), [1.; 3], [1.; 3]) {
        return translation_axis(target, reference);
    }
    None
}

fn groups(samples: &[Sample]) -> impl Iterator<Item = &[Sample]> {
    samples.chunk_by(|left, right| left.0 == right.0)
}

fn matched<'a>(
    samples: &'a [Sample],
    peer: &'a [Sample],
) -> impl Iterator<Item = Option<(&'a [Sample], &'a [Sample])>> {
    let mut available = groups(samples);
    groups(peer).map(move |corresponding| {
        let key = corresponding.first()?.0;
        let group = available.find(|g| g.first().is_some_and(|sample| sample.0 == key))?;
        (group.len() >= corresponding.len()).then_some((group, corresponding))
    })
}

fn anchors(
    samples: &[Sample],
    peer: &[Sample],
    relation: &Relation,
) -> Option<Vec<(Point, Point)>> {
    let mut pairs = Vec::new();
    for pair in matched(samples, peer) {
        let (group, corresponding) = pair?;
        if let ([(_, position)], [(_, reflection)]) = (group, corresponding) {
            pairs.push((*position, relation.reflect(*reflection)));
        }
    }
    // A fourth correspondence independently checks the three points that define a rigid basis.
    (pairs.len() >= 4).then_some(pairs)
}

fn fits(target: &Bounds, observed: &Bounds, relation: &Relation) -> bool {
    target
        .min
        .iter()
        .zip(observed.min)
        .all(|(&lo, value)| value >= lo - BOUNDS_EPSILON)
        && target
            .max
            .iter()
            .zip(observed.max)
            .all(|(&hi, value)| value <= hi + BOUNDS_EPSILON)
        && (matches!(relation, Relation::Translated { .. })
            || target
                .center()
                .zip(observed.center())
                .all(|(a, b)| (a - b).abs() <= BOUNDS_EPSILON))
}

pub(super) fn correction(
    samples: &[Sample],
    peer: &[Sample],
    relation: &Relation,
    target: &Bounds,
) -> Option<Transform> {
    let mut raw = Bounds::EMPTY;
    for &(_, vertex) in samples {
        raw.include(vertex);
    }
    if !target.disjoint(&raw, target.half_extents().fold(0., f32::max)) {
        return None;
    }
    let pairs = anchors(samples, peer, relation)?;
    let transform = relation.transform(&pairs)?;
    let mut expected = Bounds::EMPTY;
    let mut mapped = Bounds::EMPTY;
    for &(_, vertex) in samples {
        mapped.include(point(transform, vertex));
    }
    for pair in matched(samples, peer) {
        let (group, corresponding) = pair?;
        for &(_, other) in corresponding {
            let reflection = relation.reflect(other);
            expected.include(reflection);
            if !group.iter().any(|&(_, vertex)| {
                squared(subtract(point(transform, vertex), reflection)) <= BOUNDS_EPSILON.powi(2)
            }) {
                return None;
            }
        }
    }
    (fits(target, &expected, relation)
        && fits(target, &mapped, relation)
        && expected.matches_faces(&mapped))
    .then_some(transform)
}
