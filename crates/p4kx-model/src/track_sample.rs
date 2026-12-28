// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::{BoneTransform, Keys, Track};

type Quaternion = [f32; 4];

impl Track {
    /// Samples local keys in source frames, retaining the supplied pose on absent channels.
    #[must_use]
    pub fn sample(&self, frame: f32, base: BoneTransform) -> BoneTransform {
        BoneTransform {
            rotation: self
                .rotations
                .as_ref()
                .and_then(|keys| sample(keys, frame, |a, b, t| slerp(*a, *b, t)))
                .unwrap_or(base.rotation),
            translation: self
                .translations
                .as_ref()
                .and_then(|keys| sample(keys, frame, |a, b, t| lerp(*a, *b, t)))
                .unwrap_or(base.translation),
        }
    }
}

/// Returns the value of `keys` at `frame`: the first before the first key, the last after the
/// last, and `mix` between the neighbours otherwise.
fn sample<T: Copy>(keys: &Keys<T>, frame: f32, mix: impl Fn(&T, &T, f32) -> T) -> Option<T> {
    let (&last_frame, &last) = keys.frames.last().zip(keys.values.last())?;
    let (&first_frame, &first) = keys.frames.first().zip(keys.values.first())?;
    if frame <= f32::from(first_frame) {
        return Some(first);
    }
    if frame >= f32::from(last_frame) {
        return Some(last);
    }
    let upper = keys.frames.partition_point(|&at| f32::from(at) <= frame);
    let before = upper.checked_sub(1)?;
    let (from, to) = (keys.values.get(before)?, keys.values.get(upper)?);
    let start = f32::from(*keys.frames.get(before)?);
    let end = f32::from(*keys.frames.get(upper)?);
    let fraction = ((frame - start) / (end - start).max(f32::EPSILON)).clamp(0.0, 1.0);
    Some(mix(from, to, fraction))
}

const NEARLY_PARALLEL: f32 = 0.9995;

pub(crate) fn dot4(a: Quaternion, b: Quaternion) -> f32 {
    a[0].mul_add(b[0], a[1].mul_add(b[1], a[2].mul_add(b[2], a[3] * b[3])))
}

/// Normalises a rotation, using identity for a degenerate input.
#[must_use]
pub fn normalised(q: Quaternion) -> Quaternion {
    let length = dot4(q, q).sqrt();
    if length.is_finite() && length > f32::EPSILON {
        q.map(|value| value / length)
    } else {
        BoneTransform::IDENTITY.rotation
    }
}

/// Returns the rotation `fraction` of the way from `a` to `b`, both unit quaternions in one
/// hemisphere, along the shorter arc.
#[must_use]
pub fn slerp(a: Quaternion, b: Quaternion, fraction: f32) -> Quaternion {
    let cosine = dot4(a, b);
    let (b, cosine) = if cosine < 0.0 {
        (b.map(|value| -value), -cosine)
    } else {
        (b, cosine)
    };
    let (from, to) = if cosine > NEARLY_PARALLEL {
        (1.0 - fraction, fraction)
    } else {
        let angle = cosine.clamp(-1.0, 1.0).acos();
        let sine = angle.sin();
        (
            ((1.0 - fraction) * angle).sin() / sine,
            (fraction * angle).sin() / sine,
        )
    };
    normalised(std::array::from_fn(|axis| {
        let first = a.get(axis).copied().unwrap_or(0.0);
        let second = b.get(axis).copied().unwrap_or(0.0);
        from.mul_add(first, to * second)
    }))
}

/// Returns the point `fraction` of the way from `a` to `b`.
pub(crate) fn lerp<const N: usize>(a: [f32; N], b: [f32; N], fraction: f32) -> [f32; N] {
    std::array::from_fn(|axis| {
        let first = a.get(axis).copied().unwrap_or(0.0);
        let second = b.get(axis).copied().unwrap_or(0.0);
        (second - first).mul_add(fraction, first)
    })
}
