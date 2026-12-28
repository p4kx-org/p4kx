// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{AimDirection, AimPose, Animation, Mode, multiply_quaternions, unit};
use crate::aim_definition::Link;
use crate::bone_extend::rotate;
use crate::track_sample::lerp;
use crate::{BoneTransform, Track};
use std::collections::HashMap;
use std::sync::Arc;

/// A direction in neutral space or a linear target path in model metres.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum AimMotion {
    /// A constant direction relative to the moving rig.
    Angles(AimDirection),
    /// A target with optional processing.
    Tracking(AimTarget),
    /// A fixed point or a segment traversed over the duration of a clip.
    Target {
        /// Initial XYZ position, Z up.
        start: [f32; 3],
        /// Optional final XYZ position.
        end: Option<[f32; 3]>,
    },
}

/// Model-space tracking controls shared between preview and GLB output.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct AimTarget {
    /// Initial point in model metres.
    pub start: [f32; 3],
    /// Optional final point reached at the last source frame.
    pub end: Option<[f32; 3]>,
    /// Damping time in milliseconds. Zero disables smoothing.
    pub smooth_ms: u16,
    /// Correct the spine and solve compatible hand targets.
    pub procedural: bool,
}

impl AimTarget {
    /// Returns an unfiltered target path.
    #[must_use]
    pub const fn new(start: [f32; 3], end: Option<[f32; 3]>) -> Self {
        Self {
            start,
            end,
            smooth_ms: 0,
            procedural: false,
        }
    }
}

impl AimMotion {
    /// Returns the target and its processing settings, if any.
    #[must_use]
    pub const fn tracking(self) -> Option<AimTarget> {
        match self {
            Self::Angles(_) => None,
            Self::Target { start, end } => Some(AimTarget::new(start, end)),
            Self::Tracking(target) => Some(target),
        }
    }

    /// Returns the model-space target at a normalised playback position.
    #[must_use]
    pub fn target(self, fraction: f32) -> Option<[f32; 3]> {
        let target = self.tracking()?;
        Some(target.end.map_or(target.start, |point| {
            lerp(target.start, point, fraction.clamp(0.0, 1.0))
        }))
    }
}

/// A directional layer could not be evaluated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum AimError {
    /// A complete, timed base animation is required.
    #[error("AIM overlay requires a matching non-additive timed animation")]
    Base,
    /// The requested output would exceed the animation limits.
    #[error("AIM overlay exceeds the frame or key limit")]
    Limit,
    /// The target cannot be transformed to the neutral frame.
    #[error("invalid AIM target or missing directional reference joints")]
    Target,
    /// The record has no supported active correction chain.
    #[error("procedural AIM requires an active spine chain and compatible AimAdjust metadata")]
    Rig,
    /// The directional record has no usable sample.
    #[error("degenerate AIM blend")]
    Blend,
}

#[derive(Default)]
pub(super) struct Current<'a> {
    tracks: &'a [Track],
    indices: Option<&'a HashMap<u32, usize>>,
    frame: f32,
}

impl<'a> Current<'a> {
    pub(super) fn new(
        base: Option<&'a Animation>,
        indices: &'a HashMap<u32, usize>,
        frame: f32,
    ) -> Self {
        Self {
            tracks: base.map_or(&[], |clip| clip.tracks.as_slice()),
            indices: Some(indices),
            frame,
        }
    }

    pub(super) fn local(&self, id: u32, bind: BoneTransform) -> BoneTransform {
        self.indices
            .and_then(|map| map.get(&id))
            .and_then(|&i| self.tracks.get(i))
            .map_or(bind, |track| track.sample(self.frame, bind))
    }
}

pub(super) fn index(base: Option<&Animation>) -> HashMap<u32, usize> {
    let mut existing = HashMap::new();
    if let Some(clip) = base {
        for (i, track) in clip.tracks.iter().enumerate() {
            existing.entry(track.controller_id).or_insert(i);
        }
    }
    existing
}

impl AimPose {
    /// Whether this skeleton supplies both target reference chains and the grid correction.
    #[must_use]
    pub const fn can_track(&self) -> bool {
        self.reference.is_some() && self.correction.is_some()
    }

    fn neutral(&self, chain: &[Link], current: &Current<'_>) -> Option<BoneTransform> {
        let middle = self.poses.get(self.poses.len() / 2)?;
        let mut world = BoneTransform::IDENTITY;
        for link in chain {
            let mut local = current.local(link.controller, link.bind);
            if let Some(i) = link.slot
                && self.active & (1 << i) != 0
            {
                let joint = self.joints.get(i)?;
                if matches!(joint.rotation, Mode::Override) {
                    local.rotation = unit(*middle.rotations.get(i)?)?;
                }
                if let Some((slot, Mode::Override)) = joint.position {
                    local.translation = *middle.positions.get(slot)?;
                }
            }
            world = world.then(&local);
            world.rotation = unit(world.rotation)?;
        }
        Some(world)
    }

    fn target_basis(&self, current: &Current<'_>) -> Option<BoneTransform> {
        let reference = self.reference.as_ref()?;
        let parameter = self.neutral(&reference.parameter, current)?;
        let origin = if Arc::ptr_eq(&reference.start, &reference.parameter) {
            parameter.translation
        } else {
            self.neutral(&reference.start, current)?.translation
        };
        Some(BoneTransform {
            translation: origin,
            rotation: unit(multiply_quaternions(parameter.rotation, self.correction?))?,
        })
    }

    fn filtered_point(
        &self,
        current: &Current<'_>,
        target: [f32; 3],
        aim: AimDirection,
    ) -> Option<[f32; 3]> {
        let basis = self.target_basis(current)?;
        // A polar round trip can turn a point at the sight into a sideways offset.
        if Self::target_angles(basis, target)? == aim {
            return Some(target);
        }
        let [tx, ty, tz] = target;
        let [ox, oy, oz] = basis.translation;
        let range = (tx - ox).hypot(ty - oy).hypot(tz - oz);
        let [yaw, pitch] = aim.degrees();
        let (left, forward) = yaw.to_radians().sin_cos();
        let (down, horizontal) = pitch.to_radians().sin_cos();
        let ray = [-left * horizontal, forward * horizontal, -down];
        let mut point = basis.translation;
        for (value, axis) in point.iter_mut().zip(rotate(basis.rotation, ray)) {
            *value = range.mul_add(axis, *value);
        }
        point.into_iter().all(f32::is_finite).then_some(point)
    }

    pub(super) fn direction(
        &self,
        current: &Current<'_>,
        motion: AimMotion,
        fraction: f32,
    ) -> Option<AimDirection> {
        if let AimMotion::Angles(direction) = motion {
            return Some(direction);
        }
        Self::target_angles(self.target_basis(current)?, motion.target(fraction)?)
    }

    fn target_angles(basis: BoneTransform, target: [f32; 3]) -> Option<AimDirection> {
        let [x, y, z, w] = basis.rotation;
        let [tx, ty, tz] = target;
        let [ox, oy, oz] = basis.translation;
        let offset = [tx - ox, ty - oy, tz - oz];
        let [right, forward, up] = rotate([-x, -y, -z, w], offset);
        if ![right, forward, up].into_iter().all(f32::is_finite) {
            return None;
        }
        let horizontal = right.hypot(forward);
        // Allow for rotation round-off near the vertical axis.
        let yaw = if horizontal <= f32::EPSILON * up.abs().max(1.0) * 4.0 {
            0.0
        } else {
            (-right).atan2(forward)
        };
        let pitch = if horizontal.hypot(up) <= f32::EPSILON {
            0.0
        } else {
            (-up).atan2(horizontal)
        };
        AimDirection::new(yaw.to_degrees(), pitch.to_degrees())
    }
}

/// A reusable sparse overlay for the viewer. Bind its single-key tracks once.
#[derive(Debug)]
pub struct AimFrame {
    pub(super) indices: HashMap<u32, usize>,
    pub(super) filter: Option<super::filter::Filter>,
    pub(super) clip: Arc<Animation>,
    direction: AimDirection,
    pub(super) last: u16,
}

impl AimFrame {
    /// Prepares the active channels for a fixed pair of pose and base clip.
    ///
    /// # Errors
    /// Fails for unsupported base timing or an invalid neutral sample.
    pub fn new(pose: &AimPose, base: Option<&Animation>) -> Result<Self, AimError> {
        let mut layer = Self::prepare(pose, base)?;
        layer.update(pose, base, AimMotion::Angles(AimDirection::default()), 0.0)?;
        Ok(layer)
    }

    pub(super) fn prepare(pose: &AimPose, base: Option<&Animation>) -> Result<Self, AimError> {
        let indices = index(base);
        let last = base.map_or(Ok(1), |base| pose.check_base(base, &indices))?;
        let direction = AimDirection::default();
        let clip = Arc::new(pose.channels());
        Ok(Self {
            indices,
            filter: None,
            clip,
            direction,
            last,
        })
    }

    /// Updates the overlay on the same pose and base at a source frame.
    ///
    /// # Errors
    /// Discard this frame if the target or any joint cannot be resolved.
    pub fn update(
        &mut self,
        pose: &AimPose,
        base: Option<&Animation>,
        motion: AimMotion,
        frame: f32,
    ) -> Result<(), AimError> {
        if !frame.is_finite() {
            return Err(AimError::Target);
        }
        let frame = frame.clamp(0.0, f32::from(self.last));
        let fraction = frame / f32::from(self.last);
        let target = motion.tracking();
        if base.is_none() && target.is_some_and(|t| t.end.is_some() || t.smooth_ms > 0) {
            return Err(AimError::Base);
        }
        self.direction = if let Some(t) = target.filter(|t| t.smooth_ms > 0) {
            self.filtered(pose, base.ok_or(AimError::Base)?, t, frame)?
        } else {
            self.filter = None;
            let current = Current::new(base, &self.indices, frame);
            pose.direction(&current, motion, fraction)
                .ok_or(AimError::Target)?
        };
        let current = Current::new(base, &self.indices, frame);
        let clip = Arc::make_mut(&mut self.clip);
        if base.is_none() || clip.name.is_empty() {
            clip.name = pose.label(self.direction).ok_or(AimError::Blend)?;
        }
        let mut tracks = clip.tracks.iter_mut();
        pose.visit(self.direction, &current, |id, q, t| {
            let track = tracks.next().filter(|track| track.controller_id == id)?;
            *track.rotations.as_mut()?.values.first_mut()? = q;
            if let Some(t) = t {
                *track.translations.as_mut()?.values.first_mut()? = t;
            }
            Some(())
        })
        .ok_or(AimError::Blend)?;
        if let Some(t) = target.filter(|t| t.procedural) {
            let mut point = motion.target(fraction).ok_or(AimError::Target)?;
            if t.smooth_ms > 0 {
                point = pose
                    .filtered_point(&current, point, self.direction)
                    .ok_or(AimError::Target)?;
            }
            pose.correct(&current, clip, point)?;
        }
        Ok(())
    }

    /// Returns the last solved direction and the local overlay channels.
    #[must_use]
    pub const fn sample(&self) -> (AimDirection, &Arc<Animation>) {
        (self.direction, &self.clip)
    }
}
