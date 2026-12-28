// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::Playback;
use p4kx_extraction::model::{AimDirection, AimError, AimFrame, AimMotion, AimPose, Animation};
use p4kx_render::Sample;
use std::sync::Arc;

#[derive(Debug)]
pub(super) struct Layer {
    index: usize,
    pose: Arc<AimPose>,
    motion: AimMotion,
    frame: AimFrame,
    bindings: Vec<Option<u32>>,
}

impl Layer {
    pub(super) fn sample(&self) -> Sample<'_> {
        Sample {
            animation: self.frame.sample().1,
            bindings: &self.bindings,
            frame: 0.0,
        }
    }
}

/// Immutable selection for a background GLB export.
#[derive(Clone, Debug)]
pub(crate) struct AimExport {
    pose: Arc<AimPose>,
    motion: AimMotion,
    base: Option<(Arc<[Animation]>, usize)>,
}

impl PartialEq for AimExport {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.pose, &other.pose)
            && self.motion == other.motion
            && match (&self.base, &other.base) {
                (Some((a, i)), Some((b, j))) => i == j && Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }
}

impl AimExport {
    pub(crate) fn bake(&self) -> Result<Animation, AimError> {
        let base = self
            .base
            .as_ref()
            .and_then(|(clips, index)| clips.get(*index));
        self.pose.bake(base, self.motion)
    }
}

impl Playback {
    pub(crate) fn aim_export(&self) -> Option<AimExport> {
        let layer = self.layer.as_ref()?;
        let base = self
            .selected
            .filter(|&index| index < self.animations.len())
            .map(|index| (Arc::clone(&self.animations), index));
        Some(AimExport {
            pose: Arc::clone(&layer.pose),
            motion: layer.motion,
            base,
        })
    }

    /// Returns the last solved direction and the active local channels.
    #[must_use]
    pub fn sampled_aim(&self) -> Option<(AimDirection, &Arc<Animation>)> {
        Some(self.layer.as_ref()?.frame.sample())
    }

    /// Index of the selected AIM in the animation list.
    #[must_use]
    pub fn selected_aim(&self) -> Option<usize> {
        self.layer.as_ref().map(|layer| layer.index)
    }

    /// Returns the active direction or target path.
    #[must_use]
    pub fn aim_motion(&self) -> Option<AimMotion> {
        self.layer.as_ref().map(|layer| layer.motion)
    }

    pub(crate) fn can_track(&self) -> bool {
        self.layer
            .as_ref()
            .is_some_and(|layer| layer.pose.can_track())
    }

    pub(crate) fn can_correct(&self) -> bool {
        self.layer
            .as_ref()
            .is_some_and(|layer| layer.pose.can_correct())
    }

    pub(crate) const fn aim_failed(&self) -> bool {
        self.aim_failed
    }

    pub(super) fn clear_aim(&mut self) {
        if self.selected.is_some_and(|at| at >= self.animations.len()) {
            self.selected = None;
        }
        self.layer = None;
        self.stale = true;
        self.aim_failed = false;
    }

    pub(super) fn set_motion(&mut self, motion: AimMotion) {
        if let Some(layer) = &mut self.layer {
            layer.motion = motion;
            self.update_layer();
            self.stale = true;
        }
    }

    pub(super) fn select_aim(&mut self, at: usize) {
        let Some(pose) = self.aims.get(at - self.animations.len()) else {
            return;
        };
        let base = self
            .selected
            .filter(|_| self.can_play())
            .and_then(|index| self.animations.get(index));
        let Ok(frame) = AimFrame::new(pose, base) else {
            self.clear_aim();
            self.aim_failed = true;
            return;
        };
        let bindings = self.skeleton.bind(frame.sample().1);
        let motion = AimMotion::Angles(AimDirection::default());
        self.layer = Some(Layer {
            index: at,
            pose: Arc::clone(pose),
            frame,
            motion,
            bindings,
        });
        if base.is_none() {
            self.selected = Some(at);
        }
        self.update_layer();
        self.stale = true;
    }

    pub(super) fn update_layer(&mut self) {
        let Some(layer) = &mut self.layer else {
            return;
        };
        let base = self.selected.and_then(|index| self.animations.get(index));
        let frame = base.map_or(0.0, |clip| self.time * f32::from(clip.frames_per_second));
        self.aim_failed = layer
            .frame
            .update(&layer.pose, base, layer.motion, frame)
            .is_err();
        if self.aim_failed {
            self.clear_aim();
            self.aim_failed = true;
        }
    }
}
