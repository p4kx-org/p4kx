// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::motion::Current;
use super::{AimDirection, AimError, AimFrame, AimMotion, AimPose, AimTarget, Animation};

/// Angular speed limit per axis in degrees per second.
const MAX_SPEED: f32 = 3600.0;

#[derive(Clone, Copy, Debug)]
pub(super) struct Filter {
    target: AimTarget,
    frame: u16,
    angles: [f32; 2],
    rates: [f32; 2],
}

impl Filter {
    fn step(&mut self, goal: AimDirection, dt: f32) {
        let time = f32::from(self.target.smooth_ms) / 1000.0;
        let frequency = 2.0 / time;
        let x = frequency * dt;
        // Cubic approximation of exp(-x) for a critically damped spring.
        let decay = 1.0 / 0.235_f32.mul_add(x, 0.48).mul_add(x, 1.0).mul_add(x, 1.0);
        // Sub-frame damping times must still allow one source step of movement.
        let limit = MAX_SPEED * time.max(dt);
        let [yaw, pitch] = goal.degrees();
        let [horizontal, vertical] = &mut self.angles;
        let [turn, tilt] = &mut self.rates;
        let advance = |value: &mut f32, rate: &mut f32, delta: f32| {
            let error = delta.clamp(-limit, limit);
            let shift = frequency.mul_add(error, *rate) * dt;
            *rate = (-frequency).mul_add(shift, *rate) * decay;
            *value = (error + shift).mul_add(decay, *value - error);
        };
        // The grid has distinct rear poses. Limit the spring input when the spine follows it.
        let mut difference = *horizontal - yaw;
        if self.target.procedural {
            difference = difference.clamp(-180.0, 180.0);
        }
        advance(horizontal, turn, difference);
        *horizontal = horizontal.clamp(-180.0, 180.0);
        let difference = *vertical - pitch;
        advance(vertical, tilt, difference);
        *vertical = vertical.clamp(-90.0, 90.0);
    }
}

impl AimFrame {
    pub(super) fn filtered(
        &mut self,
        pose: &AimPose,
        base: &Animation,
        target: AimTarget,
        frame: f32,
    ) -> Result<AimDirection, AimError> {
        let last = f32::from(self.last);
        let goal = |at| {
            let current = Current::new(Some(base), &self.indices, at);
            pose.direction(&current, AimMotion::Tracking(target), at / last)
                .ok_or(AimError::Target)
        };
        let mut state = match self.filter {
            Some(state) if state.target == target && f32::from(state.frame) <= frame => state,
            _ => Filter {
                target,
                frame: 0,
                angles: goal(0.0)?.degrees(),
                rates: [0.0; 2],
            },
        };
        let fps = f32::from(base.frames_per_second);
        while state.frame < self.last {
            let next = state.frame + 1;
            if f32::from(next) > frame {
                break;
            }
            state.frame = next;
            state.step(goal(f32::from(state.frame))?, 1.0 / fps);
        }
        // Only whole source frames advance the cache. Subframes cannot change a later seek.
        self.filter = Some(state);
        let extra = frame - f32::from(state.frame);
        if extra > 0.0 && state.frame < self.last {
            let from = state.angles;
            state.step(goal(f32::from(state.frame + 1))?, 1.0 / fps);
            state.angles = crate::track_sample::lerp(from, state.angles, extra);
        }
        let [yaw, pitch] = state.angles;
        AimDirection::new(yaw, pitch).ok_or(AimError::Target)
    }
}
