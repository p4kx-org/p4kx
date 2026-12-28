// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::motion::Current;
use super::{AimError, AimPose, Animation, unit};
use crate::aim_definition::{Arm, Link, Rig};
use crate::bone_extend::{multiply, rotate};
use crate::track_sample::{lerp, slerp};
use crate::{BoneTransform, Track};

type Vector = [f32; 3];
type Rotation = [f32; 4];
const FORWARD: Vector = [0.0, 1.0, 0.0];
const PASSES: usize = 4;
const STEP_ATTEMPTS: usize = 4;
const ARM_PASSES: usize = 8;
const MIN_ANGLE: f32 = 0.001;
// Additional rotation relative to the sampled directional pose, in radians.
const MAX_BONE_TURN: f32 = 15_f32.to_radians();
const MAX_SPINE_TURN: f32 = 60_f32.to_radians();
const HAND_TOLERANCE: f32 = 0.0005;

fn inverse([x, y, z, w]: Rotation) -> Rotation {
    [-x, -y, -z, w]
}

fn difference([x, y, z]: Vector, [other_x, other_y, other_z]: Vector) -> Vector {
    [x - other_x, y - other_y, z - other_z]
}

fn length([x, y, z]: Vector) -> f32 {
    x.hypot(y).hypot(z)
}

fn direction(v: Vector) -> Option<Vector> {
    let magnitude = length(v);
    (magnitude.is_finite() && magnitude > f32::EPSILON).then(|| v.map(|value| value / magnitude))
}

fn dot([x, y, z]: Vector, [other_x, other_y, other_z]: Vector) -> f32 {
    x.mul_add(other_x, y.mul_add(other_y, z * other_z))
        .clamp(-1.0, 1.0)
}

fn perpendicular([x, y, z]: Vector) -> Option<Vector> {
    direction(if x.abs() > z.abs() {
        [-y, x, 0.0]
    } else {
        [0.0, -z, y]
    })
}

fn arc([x, y, z]: Vector, [other_x, other_y, other_z]: Vector) -> Option<Rotation> {
    let scalar = 1.0 + dot([x, y, z], [other_x, other_y, other_z]);
    if scalar < f32::EPSILON {
        // Opposite directions have no preferred turn axis.
        let [axis_x, axis_y, axis_z] = perpendicular([x, y, z])?;
        return Some([axis_x, axis_y, axis_z, 0.0]);
    }
    unit([
        y.mul_add(other_z, -z * other_y),
        z.mul_add(other_x, -x * other_z),
        x.mul_add(other_y, -y * other_x),
        scalar,
    ])
}

fn active(mask: u128, link: &Link) -> Option<usize> {
    let bit = 1_u128 << link.slot?;
    (mask & bit != 0).then(|| (mask & (bit - 1)).count_ones() as usize)
}

impl AimPose {
    /// Whether this AIM has an active correction chain from the skeleton definition.
    #[must_use]
    pub fn can_correct(&self) -> bool {
        self.can_track()
            && self.rig.as_ref().is_some_and(|rig| {
                rig.sight.get(rig.spine.clone()).is_some_and(|links| {
                    links.iter().all(|link| active(self.active, link).is_some())
                })
            })
    }

    pub(super) fn correct(
        &self,
        current: &Current<'_>,
        clip: &mut Animation,
        target: Vector,
    ) -> Result<(), AimError> {
        let rig = self
            .rig
            .as_ref()
            .filter(|_| self.can_correct())
            .ok_or(AimError::Rig)?;
        let mut layer = Layer {
            mask: self.active,
            current,
            tracks: &mut clip.tracks,
        };
        layer.spine(rig, target).ok_or(AimError::Blend)?;
        for arm in &rig.arms {
            layer.arm(arm).ok_or(AimError::Blend)?;
        }
        Ok(())
    }
}

struct Layer<'a> {
    mask: u128,
    current: &'a Current<'a>,
    tracks: &'a mut [Track],
}

impl Layer<'_> {
    fn local(&self, link: &Link) -> BoneTransform {
        let base = self.current.local(link.controller, link.bind);
        active(self.mask, link)
            .and_then(|i| self.tracks.get(i))
            .map_or(base, |track| track.sample(0.0, base))
    }

    fn world(&self, chain: &[Link]) -> Option<BoneTransform> {
        let mut world = BoneTransform::IDENTITY;
        for link in chain {
            world = world.then(&self.local(link));
            world.rotation = unit(world.rotation)?;
        }
        Some(world)
    }

    fn turn(&mut self, chain: &[Link], delta: Rotation) -> Option<()> {
        let (joint, ancestors) = chain.split_last()?;
        let parent = self.world(ancestors)?.rotation;
        let local = multiply(inverse(parent), multiply(delta, parent));
        let track = self.tracks.get_mut(active(self.mask, joint)?)?;
        let key = track.rotations.as_mut()?.values.first_mut()?;
        *key = unit(multiply(local, *key))?;
        Some(())
    }

    fn turned_sight(
        &self,
        rig: &Rig,
        turn: Rotation,
        next: &mut [Rotation],
    ) -> Option<BoneTransform> {
        let mut world = BoneTransform::IDENTITY;
        for (i, link) in rig.sight.iter().enumerate() {
            let mut local = self.local(link);
            if rig.spine.contains(&i) {
                let delta = multiply(inverse(world.rotation), multiply(turn, world.rotation));
                local.rotation = unit(multiply(delta, local.rotation))?;
                *next.get_mut(i - rig.spine.start)? = local.rotation;
            }
            world = world.then(&local);
            world.rotation = unit(world.rotation)?;
        }
        Some(world)
    }

    fn spine(&mut self, rig: &Rig, target: Vector) -> Option<()> {
        let count = f32::from(u8::try_from(rig.spine.len()).ok()?);
        let mut remaining = MAX_SPINE_TURN.min(count * MAX_BONE_TURN);
        let mut next = &mut [BoneTransform::IDENTITY.rotation; u128::BITS as usize];
        let mut best = &mut [BoneTransform::IDENTITY.rotation; u128::BITS as usize];
        for _ in 0..PASSES {
            let camera = self.world(&rig.sight)?;
            let Some(want) = direction(difference(target, camera.translation)) else {
                break;
            };
            let forward = rotate(camera.rotation, FORWARD);
            let error = dot(forward, want).acos();
            // The shortest turn axis is ambiguous directly behind the sight.
            remaining = remaining.min(std::f32::consts::PI - error);
            let mut step = error.min(remaining);
            if step < MIN_ANGLE {
                break;
            }
            let correction = arc(forward, want)?;
            let [axis_x, axis_y, axis_z, _] = correction;
            let mut best_error = error;
            let mut accepted = 0.0;
            for _ in 0..STEP_ATTEMPTS {
                let turn = slerp(
                    BoneTransform::IDENTITY.rotation,
                    correction,
                    step / error / count,
                );
                let sight = self.turned_sight(rig, turn, next)?;
                let Some(goal) = direction(difference(target, sight.translation)) else {
                    step *= 0.5;
                    continue;
                };
                let heading = rotate(sight.rotation, FORWARD);
                let residual = dot(heading, goal).acos();
                if residual < best_error {
                    best_error = residual;
                    accepted = step;
                    (best, next) = (next, best);
                }
                if residual < MIN_ANGLE {
                    break;
                }
                let [x, y, z, _] = arc(heading, goal)?;
                if dot([axis_x, axis_y, axis_z], [x, y, z]) < 0.0 {
                    // Interpolate across a sign change before spending the turn budget.
                    step *= error / (error + residual);
                } else if accepted > 0.0 {
                    break;
                } else {
                    step *= 0.5;
                }
            }
            if accepted == 0.0 {
                break;
            }
            remaining -= accepted;
            for (joint, &rotation) in rig.sight.get(rig.spine.clone())?.iter().zip(best.iter()) {
                let track = self.tracks.get_mut(active(self.mask, joint)?)?;
                *track.rotations.as_mut()?.values.first_mut()? = rotation;
            }
        }
        Some(())
    }

    fn arm(&mut self, arm: &Arm) -> Option<()> {
        let start = arm.hand.len().checked_sub(4)?;
        let wrist = arm.hand.len().checked_sub(1)?;
        if active(self.mask, &arm.weight).is_none()
            || active(self.mask, arm.target.last()?).is_none()
            || arm
                .hand
                .get(start..)?
                .iter()
                .any(|link| active(self.mask, link).is_none())
        {
            return Some(());
        }
        let [weight, ..] = self.local(&arm.weight).translation;
        let weight = weight.clamp(0.0, 1.0);
        if weight == 0.0 {
            return Some(());
        }
        let target = self.world(&arm.target)?;
        let hand = self.world(&arm.hand)?;
        let goal = lerp(hand.translation, target.translation, weight);
        for _ in 0..ARM_PASSES {
            for at in (start..wrist).rev() {
                let tip = self.world(&arm.hand)?.translation;
                if length(difference(goal, tip)) <= HAND_TOLERANCE {
                    return self.orient(arm, slerp(hand.rotation, target.rotation, weight));
                }
                self.point(arm.hand.get(..=at)?, tip, goal)?;
            }
        }
        self.bend(&arm.hand, goal)?;
        self.orient(arm, slerp(hand.rotation, target.rotation, weight))
    }

    // Collinear contractions give no turn axis to coordinate descent.
    fn bend(&mut self, chain: &[Link], goal: Vector) -> Option<()> {
        let (_, elbow_chain) = chain.split_last()?;
        let (_, upper_chain) = elbow_chain.split_last()?;
        let upper = self.world(upper_chain)?;
        let elbow = self.world(elbow_chain)?.translation;
        let tip = self.world(chain)?.translation;
        let arm = difference(elbow, upper.translation);
        let reach = difference(goal, upper.translation);
        let distance = length(reach);
        let first = length(arm);
        let second = length(difference(tip, elbow));
        if distance < (first - second).abs() || distance > first + second {
            return Some(());
        }
        let (Some(axis), Some(from)) = (direction(reach), direction(arm)) else {
            return Some(());
        };
        let projection = dot(from, axis);
        let pole = difference(from, axis.map(|v| v * projection));
        let bend_axis = if length(pole) > MIN_ANGLE {
            direction(pole)?
        } else {
            let local = rotate(inverse(upper.rotation), axis);
            rotate(upper.rotation, perpendicular(local)?)
        };
        let cosine = (((-second).mul_add(second, first.mul_add(first, distance * distance)))
            / (2.0 * first * distance))
            .clamp(-1.0, 1.0);
        let sine = (-cosine).mul_add(cosine, 1.0).sqrt();
        let mut wanted = axis.map(|v| v * cosine);
        for (value, offset) in wanted.iter_mut().zip(bend_axis) {
            *value = sine.mul_add(offset, *value);
        }
        self.turn(upper_chain, arc(from, wanted)?)?;
        self.point(elbow_chain, self.world(chain)?.translation, goal)
    }

    fn point(&mut self, chain: &[Link], tip: Vector, goal: Vector) -> Option<()> {
        let pivot = self.world(chain)?.translation;
        if let Some(from) = direction(difference(tip, pivot))
            && let Some(to) = direction(difference(goal, pivot))
        {
            self.turn(chain, arc(from, to)?)?;
        }
        Some(())
    }

    fn orient(&mut self, arm: &Arm, rotation: Rotation) -> Option<()> {
        let current = self.world(&arm.hand)?.rotation;
        self.turn(&arm.hand, multiply(rotation, inverse(current)))
    }
}

#[cfg(test)]
#[path = "aim_ik_tests.rs"]
mod tests;
