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
const ARM_PASSES: usize = 8;
const MIN_ANGLE: f32 = 0.001;
const MAX_ANGLE: f32 = 1.0;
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

fn arc([x, y, z]: Vector, [other_x, other_y, other_z]: Vector) -> Option<Rotation> {
    let scalar = 1.0 + dot([x, y, z], [other_x, other_y, other_z]);
    if scalar < f32::EPSILON {
        // Opposite directions have no preferred turn axis.
        return unit(if x.abs() > z.abs() {
            [-y, x, 0.0, 0.0]
        } else {
            [0.0, -z, y, 0.0]
        });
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

    fn try_turn(&mut self, rig: &Rig, turn: Rotation, target: Vector, error: f32) -> Option<bool> {
        let mut next = [BoneTransform::IDENTITY.rotation; u128::BITS as usize];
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
        // A nearby target can move behind the sight as the spine turns.
        let Some(want) = direction(difference(target, world.translation)) else {
            return Some(false);
        };
        if dot(rotate(world.rotation, FORWARD), want).acos() >= error {
            return Some(false);
        }
        for (joint, rotation) in rig.sight.get(rig.spine.clone())?.iter().zip(next) {
            let track = self.tracks.get_mut(active(self.mask, joint)?)?;
            *track.rotations.as_mut()?.values.first_mut()? = rotation;
        }
        Some(true)
    }

    fn spine(&mut self, rig: &Rig, target: Vector) -> Option<()> {
        let count = f32::from(u8::try_from(rig.spine.len()).ok()?);
        for _ in 0..PASSES {
            let camera = self.world(&rig.sight)?;
            let Some(want) = direction(difference(target, camera.translation)) else {
                break;
            };
            let forward = rotate(camera.rotation, FORWARD);
            let error = dot(forward, want).acos();
            if !(MIN_ANGLE..MAX_ANGLE).contains(&error) {
                break;
            }
            // Distribute a bounded world-space correction over the spine, preserving its anchor.
            let fraction = (1.0 - error / MAX_ANGLE) / (count + 1.0) / count;
            let turn = slerp(
                BoneTransform::IDENTITY.rotation,
                arc(forward, want)?,
                fraction,
            );
            if !self.try_turn(rig, turn, target, error)? {
                break;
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
                let chain = arm.hand.get(..=at)?;
                let pivot = self.world(chain)?.translation;
                if let Some(from) = direction(difference(tip, pivot))
                    && let Some(to) = direction(difference(goal, pivot))
                {
                    self.turn(chain, arc(from, to)?)?;
                }
            }
        }
        self.orient(arm, slerp(hand.rotation, target.rotation, weight))
    }

    fn orient(&mut self, arm: &Arm, rotation: Rotation) -> Option<()> {
        let current = self.world(&arm.hand)?.rotation;
        self.turn(&arm.hand, multiply(rotation, inverse(current)))
    }
}

#[cfg(test)]
mod tests {
    use super::{Arm, BoneTransform, Current, Layer, Link, Rig, Track};
    use crate::aim::single;

    fn link(slot: usize, translation: [f32; 3]) -> Link {
        Link {
            controller: 0,
            bind: BoneTransform {
                translation,
                ..BoneTransform::IDENTITY
            },
            slot: Some(slot),
        }
    }

    #[test]
    fn aim_spine_avoids_overshooting_a_near_target() -> Result<(), &'static str> {
        let rig = Rig {
            sight: vec![
                link(0, [0.0; 3]),
                link(1, [0.0; 3]),
                link(2, [0.0, 1.0, 0.0]),
            ]
            .into(),
            spine: 1..2,
            arms: Vec::new(),
        };
        let mut tracks = [Track {
            controller_id: 0,
            rotations: Some(single(BoneTransform::IDENTITY.rotation)),
            translations: None,
        }];
        let mut layer = Layer {
            mask: 2,
            current: &Current::default(),
            tracks: &mut tracks,
        };
        let before = layer.world(&rig.sight).ok_or("sight")?;
        layer.spine(&rig, [0.001, 1.01, 0.0]).ok_or("solve")?;
        assert_eq!(layer.world(&rig.sight), Some(before));
        Ok(())
    }

    #[test]
    fn aim_hand_ik_reaches_the_target_without_stretch_and_respects_zero_weight()
    -> Result<(), &'static str> {
        let mut arm = Arm {
            hand: vec![
                link(0, [0.0; 3]),
                link(1, [1.0, 0.0, 0.0]),
                link(2, [1.0, 0.0, 0.0]),
                link(3, [1.0, 0.0, 0.0]),
            ],
            target: vec![link(4, [2.0, 1.0, 0.0])],
            weight: link(5, [0.0; 3]),
        };
        let mut tracks = vec![
            Track {
                controller_id: 0,
                rotations: Some(single(BoneTransform::IDENTITY.rotation)),
                translations: None,
            };
            6
        ];
        let mut layer = Layer {
            mask: 63,
            current: &Current::default(),
            tracks: &mut tracks,
        };
        let before = layer.world(&arm.hand).ok_or("bind")?;
        layer.arm(&arm).ok_or("zero weight")?;
        assert_eq!(layer.world(&arm.hand), Some(before));
        arm.weight.bind.translation = [1.0, 0.0, 0.0];
        layer.arm(&arm).ok_or("solve")?;
        let hand = layer.world(&arm.hand).ok_or("hand")?;
        let [x, y, z] = hand.translation;
        assert!((x - 2.0).abs() < 1e-5 && (y - 1.0).abs() < 1e-5 && z.abs() < 1e-5);
        let [_, _, _, w] = hand.rotation;
        assert!((w.abs() - 1.0).abs() < 1e-5);
        assert!(
            layer
                .tracks
                .iter()
                .all(|track| track.translations.is_none())
        );
        Ok(())
    }
}
