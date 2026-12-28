// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::motion::{Current, index};
use super::{AimError, AimMotion, AimPose, Animation, Keys, Track};
use crate::MAX_ANIMATION_KEYS;
use crate::track_sample::dot4;

impl AimPose {
    pub(super) fn check_base(
        &self,
        base: &Animation,
        indices: &std::collections::HashMap<u32, usize>,
    ) -> Result<u16, AimError> {
        let last = u16::try_from(base.last_frame()).map_err(|_| AimError::Limit)?;
        if last == 0 || base.additive || base.frames_per_second == 0 {
            return Err(AimError::Base);
        }
        if !indices
            .values()
            .filter_map(|&i| base.tracks.get(i))
            .any(|track| track.key_count() > 0 && self.controllers.contains(&track.controller_id))
        {
            return Err(AimError::Base);
        }
        let count = u64::from(self.active.count_ones());
        let positions = self
            .joints
            .iter()
            .enumerate()
            .filter(|(i, j)| self.active & (1 << i) != 0 && j.position.is_some())
            .count();
        let generated = (count + positions as u64) * (u64::from(last) + 1);
        let mut kept = base.key_count() as u64;
        for (i, joint) in self.joints.iter().enumerate() {
            if self.active & (1 << i) != 0
                && let Some(track) = indices
                    .get(&joint.controller)
                    .and_then(|&at| base.tracks.get(at))
            {
                kept -= track
                    .rotations
                    .as_ref()
                    .map_or(0, |keys| keys.frames.len() as u64);
                if joint.position.is_some() {
                    kept -= track
                        .translations
                        .as_ref()
                        .map_or(0, |keys| keys.frames.len() as u64);
                }
            }
        }
        if kept + generated > MAX_ANIMATION_KEYS {
            return Err(AimError::Limit);
        }
        Ok(last)
    }

    /// Bakes local keys at the source frame rate. A fixed target also works on the bind pose.
    ///
    /// # Errors
    /// Rejects unusable base timing, oversized clips, missing target chains and degenerate blends.
    pub fn bake(&self, base: Option<&Animation>, motion: AimMotion) -> Result<Animation, AimError> {
        let Some(base) = base else {
            if matches!(motion, AimMotion::Target { end: Some(_), .. }) {
                return Err(AimError::Base);
            }
            let direction = self
                .direction(&Current::default(), motion, 0.0)
                .ok_or(AimError::Target)?;
            return self.sample(direction).ok_or(AimError::Blend);
        };
        let indices = index(Some(base));
        let last = self.check_base(base, &indices)?;
        let mut output = base.clone();
        let mut slots = Vec::new();
        for (i, joint) in self.joints.iter().enumerate() {
            if self.active & (1 << i) == 0 {
                continue;
            }
            let id = joint.controller;
            let at = indices.get(&id).copied().unwrap_or_else(|| {
                output.tracks.push(Track {
                    controller_id: id,
                    rotations: None,
                    translations: None,
                });
                output.tracks.len() - 1
            });
            let track = output.tracks.get_mut(at).ok_or(AimError::Blend)?;
            track.rotations = Some(empty(last));
            if joint.position.is_some() {
                track.translations = Some(empty(last));
            }
            slots.push(at);
        }
        for frame in 0..=last {
            let current = Current::new(Some(base), &indices, f32::from(frame));
            let fraction = f32::from(frame) / f32::from(last);
            let direction = self
                .direction(&current, motion, fraction)
                .ok_or(AimError::Target)?;
            let mut active = slots.iter();
            self.visit(direction, &current, |_, q, t| {
                let track = output.tracks.get_mut(*active.next()?)?;
                append(track, frame, q, t)
            })
            .ok_or(AimError::Blend)?;
        }
        let stem = self
            .path
            .rsplit(['/', '\\'])
            .next()
            .and_then(|name| name.rsplit_once('.'))
            .ok_or(AimError::Blend)?
            .0;
        output.name = format!("{} + {stem}", base.name);
        output.path.clone_from(&self.path);
        output.end_frame = u32::from(last);
        Ok(output)
    }
}

fn empty<T>(last: u16) -> Keys<T> {
    let capacity = usize::from(last) + 1;
    Keys {
        frames: Vec::with_capacity(capacity),
        values: Vec::with_capacity(capacity),
    }
}

fn append(
    track: &mut Track,
    frame: u16,
    mut rotation: [f32; 4],
    translation: Option<[f32; 3]>,
) -> Option<()> {
    let rotations = track.rotations.as_mut()?;
    if rotations
        .values
        .last()
        .is_some_and(|&last| dot4(last, rotation) < 0.0)
    {
        rotation = rotation.map(|v| -v);
    }
    rotations.frames.push(frame);
    rotations.values.push(rotation);
    if let Some(value) = translation {
        let translations = track.translations.as_mut()?;
        translations.frames.push(frame);
        translations.values.push(value);
    }
    Some(())
}
