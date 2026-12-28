// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{AimDirection, AimPose, Animation, Mode, multiply_quaternions, unit};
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
    /// A fixed point or a segment traversed over the duration of a clip.
    Target {
        /// Initial XYZ position, Z up.
        start: [f32; 3],
        /// Optional final XYZ position.
        end: Option<[f32; 3]>,
    },
}

impl AimMotion {
    /// Returns the model-space target at a normalised playback position.
    #[must_use]
    pub fn target(self, fraction: f32) -> Option<[f32; 3]> {
        match self {
            Self::Angles(_) => None,
            Self::Target { start, end } => {
                Some(end.map_or(start, |point| lerp(start, point, fraction.clamp(0.0, 1.0))))
            }
        }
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

    fn neutral(
        &self,
        chain: &[(u32, BoneTransform)],
        current: &Current<'_>,
    ) -> Option<BoneTransform> {
        let middle = self.poses.get(self.poses.len() / 2)?;
        let mut world = BoneTransform::IDENTITY;
        for &(id, bind) in chain {
            let mut local = current.local(id, bind);
            if let Some((i, joint)) = self
                .joints
                .iter()
                .enumerate()
                .find(|(_, j)| j.controller == id)
                && self.active & (1 << i) != 0
            {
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

    pub(super) fn direction(
        &self,
        current: &Current<'_>,
        motion: AimMotion,
        fraction: f32,
    ) -> Option<AimDirection> {
        if let AimMotion::Angles(direction) = motion {
            return Some(direction);
        }
        let reference = self.reference.as_ref()?;
        let origin = self.neutral(&reference.start, current)?.translation;
        let orientation = self.neutral(&reference.parameter, current)?.rotation;
        let [x, y, z, w] = unit(multiply_quaternions(orientation, self.correction?))?;
        let target = motion.target(fraction)?;
        let [tx, ty, tz] = target;
        let [ox, oy, oz] = origin;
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
    indices: HashMap<u32, usize>,
    clip: Arc<Animation>,
    direction: AimDirection,
    last: u16,
}

impl AimFrame {
    /// Prepares the active channels for a fixed pair of pose and base clip.
    ///
    /// # Errors
    /// Fails for unsupported base timing or an invalid neutral sample.
    pub fn new(pose: &AimPose, base: Option<&Animation>) -> Result<Self, AimError> {
        let indices = index(base);
        let last = base.map_or(Ok(1), |base| pose.check_base(base, &indices))?;
        let direction = AimDirection::default();
        let clip = Arc::new(pose.sample(direction).ok_or(AimError::Blend)?);
        Ok(Self {
            indices,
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
        if base.is_none() && matches!(motion, AimMotion::Target { end: Some(_), .. }) {
            return Err(AimError::Base);
        }
        let current = Current::new(base, &self.indices, frame);
        let fraction = frame / f32::from(self.last);
        self.direction = pose
            .direction(&current, motion, fraction.clamp(0.0, 1.0))
            .ok_or(AimError::Target)?;
        let clip = Arc::make_mut(&mut self.clip);
        if base.is_none() {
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
        .ok_or(AimError::Blend)
    }

    /// Returns the last solved direction and the local overlay channels.
    #[must_use]
    pub const fn sample(&self) -> (AimDirection, &Arc<Animation>) {
        (self.direction, &self.clip)
    }
}
