// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ops::Range;
use std::sync::Arc;

use p4kx_chunks::{ChunkFile, Container};

#[path = "aim_bake.rs"]
mod bake;
#[path = "aim_filter.rs"]
mod filter;
#[path = "aim_ik.rs"]
mod ik;
#[path = "aim_motion.rs"]
mod motion;

use crate::aim_definition::{Joint, Mode, Reference, Rig};
pub use crate::aim_grid::AimDirection;
use crate::aim_grid::Grid;
use crate::directional::{
    DIRECTIONAL_IMAGE_TYPE, DIRECTIONAL_IMAGE_VERSION, DirectionalPoseBlocks, DirectionalRecord,
    DirectionalRecords, PoseArray,
};
use crate::{AimDefinition, Animation, Keys, Track, multiply_quaternions};
use motion::Current;
pub use motion::{AimError, AimFrame, AimMotion, AimTarget};

/// A directional blend bound to the local rest transforms of a particular skeleton.
#[derive(Debug)]
pub struct AimPose {
    path: String,
    controllers: Arc<std::collections::HashSet<u32>>,
    joints: Arc<[Joint]>,
    active: u128,
    grid: Grid,
    reference: Option<Arc<Reference>>,
    rig: Option<Arc<Rig>>,
    correction: Option<[f32; 4]>,
    poses: Vec<Sample>,
}

#[derive(Debug)]
struct Sample {
    rotations: Vec<[f32; 4]>,
    positions: Vec<[f32; 3]>,
}

impl AimDefinition {
    /// Reads compatible records, omitting invalid grids and unrelated skeletons.
    /// Returns no result for an unsupported or incompletely framed image.
    #[must_use]
    pub fn poses(&self, image: &[u8]) -> Option<Vec<AimPose>> {
        let file = ChunkFile::parse(image).ok()?;
        let [chunk] = file.chunks() else { return None };
        if file.container() != Container::Ivo
            || chunk.chunk_type().id() != DIRECTIONAL_IMAGE_TYPE
            || chunk.version() != DIRECTIONAL_IMAGE_VERSION
        {
            return None;
        }
        let bytes = file.chunk_data(0)?;
        let records = DirectionalRecords::new(bytes, 0)?;
        let mut poses = Vec::new();
        let complete = records
            .visit(|_, record| {
                if let Some(pose) = self.record(bytes, &record) {
                    poses.push(pose);
                }
                Ok::<_, std::convert::Infallible>(())
            })
            .ok()?;
        complete.then_some(poses)
    }

    fn record(&self, bytes: &[u8], record: &DirectionalRecord<'_>) -> Option<AimPose> {
        let path = record.path.as_ref()?.text;
        if crc32fast::hash(path.as_bytes()) != record.aim_path_crc32 {
            return None;
        }
        let tail = slice(bytes, record.opaque_tail.clone())?;
        let (last, tail) = tail.split_first_chunk()?;
        let (hash, tail) = tail.split_first_chunk()?;
        let look = self.is_look(path, u32::from_le_bytes(*hash))?;
        let mut active = u128::from_le_bytes(*tail.get(size_of::<u32>()..)?.first_chunk()?);
        if active
            .checked_shr(u32::try_from(self.joints.len()).ok()?)
            .unwrap_or(0)
            != 0
        {
            return None;
        }
        for (i, joint) in self.joints.iter().enumerate() {
            if look && joint.skip_look {
                active &= !(1 << i);
            }
        }
        let blocks = DirectionalPoseBlocks::new(record)?;
        let count = blocks.pose_count;
        if active == 0
            || !matches!(count, 9 | 15 | 21)
            || *last != f32::from(u8::try_from(count - 1).ok()?).to_le_bytes()
        {
            return None;
        }
        let grid = Grid::read(
            slice(bytes, blocks.fixed_ranges().polar_grid)?,
            count as usize,
        )?;
        let mut poses = Vec::with_capacity(count as usize);
        let complete = blocks
            .visit(|_, block| {
                poses.push(Sample {
                    rotations: values(bytes, &block.entries4, self.joints.len()).ok_or(())?,
                    positions: values(bytes, &block.entries3, self.positions).ok_or(())?,
                });
                Ok::<_, ()>(())
            })
            .ok()?;
        complete.then_some(AimPose {
            path: path.to_owned(),
            controllers: Arc::clone(&self.controllers),
            joints: Arc::clone(&self.joints),
            active,
            grid,
            poses,
            reference: self.reference.clone(),
            rig: if look { None } else { self.rig.clone() },
            correction: orientation(slice(bytes, blocks.fixed_ranges().first_orientation)?),
        })
    }
}

fn slice(bytes: &[u8], range: Range<u64>) -> Option<&[u8]> {
    bytes.get(usize::try_from(range.start).ok()?..usize::try_from(range.end).ok()?)
}

fn values<const N: usize>(bytes: &[u8], array: &PoseArray, count: usize) -> Option<Vec<[f32; N]>> {
    if array.count as usize != count {
        return None;
    }
    let floats = slice(bytes, array.values.clone())?.as_chunks::<4>().0;
    floats
        .as_chunks::<N>()
        .0
        .iter()
        .map(|packed| {
            let value = packed.map(f32::from_le_bytes);
            value.iter().all(|v| v.is_finite()).then_some(value)
        })
        .collect()
}

impl AimPose {
    /// Returns the registered AIM path relative to Data.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Samples a static animation on the bind pose, or returns nothing for a degenerate blend.
    #[must_use]
    pub fn sample(&self, direction: AimDirection) -> Option<Animation> {
        self.bake(None, AimMotion::Angles(direction)).ok()
    }

    fn channels(&self) -> Animation {
        let tracks = self
            .joints
            .iter()
            .enumerate()
            .filter(|(i, _)| self.active & (1 << i) != 0)
            .map(|(_, joint)| Track {
                controller_id: joint.controller,
                rotations: Some(single(joint.base.rotation)),
                translations: joint.position.map(|_| single(joint.base.translation)),
            })
            .collect();
        Animation {
            name: String::new(),
            path: self.path.clone(),
            frames_per_second: 1,
            end_frame: 0,
            additive: false,
            tracks,
        }
    }

    fn label(&self, direction: AimDirection) -> Option<String> {
        let [yaw, pitch] = direction.degrees();
        let stem = self.path.rsplit(['/', '\\']).next()?.rsplit_once('.')?.0;
        Some(format!("{stem} [yaw {yaw}, pitch {pitch}]"))
    }

    fn visit(
        &self,
        direction: AimDirection,
        current: &Current<'_>,
        mut write: impl FnMut(u32, [f32; 4], Option<[f32; 3]>) -> Option<()>,
    ) -> Option<()> {
        let weights = self.grid.weights(direction, self.poses.len())?;
        let middle = self.poses.get(self.poses.len() / 2)?;

        for (i, joint) in self.joints.iter().enumerate() {
            if self.active & (1 << i) == 0 {
                continue;
            }
            let base = current.local(joint.controller, joint.base);
            let rotation = blend(&self.poses, &weights, |p| p.rotations.get(i))?;
            let rotation = match joint.rotation {
                Mode::Override => unit(rotation)?,
                Mode::Additive => {
                    let [x, y, z, w] = unit(*middle.rotations.get(i)?)?;
                    let delta = multiply_quaternions([-x, -y, -z, w], rotation);
                    unit(multiply_quaternions(base.rotation, delta))?
                }
            };
            let translations = if let Some((index, mode)) = joint.position {
                let mut value = blend(&self.poses, &weights, |p| p.positions.get(index))?;
                if matches!(mode, Mode::Additive) {
                    let rest = middle.positions.get(index)?;
                    for ((v, base), centre) in value.iter_mut().zip(base.translation).zip(rest) {
                        *v = base + (*v - centre);
                    }
                }
                if !value.iter().all(|v| v.is_finite()) {
                    return None;
                }
                Some(value)
            } else {
                None
            };
            write(joint.controller, rotation, translations)?;
        }
        Some(())
    }
}

fn orientation(bytes: &[u8]) -> Option<[f32; 4]> {
    let parts: &[[u8; 4]; 4] = bytes.as_chunks::<4>().0.try_into().ok()?;
    unit(parts.map(f32::from_le_bytes))
}

fn single<T>(value: T) -> Keys<T> {
    Keys {
        frames: vec![0],
        values: vec![value],
    }
}

fn blend<const N: usize>(
    samples: &[Sample],
    weights: &[f32],
    channel: impl Fn(&Sample) -> Option<&[f32; N]>,
) -> Option<[f32; N]> {
    // The grid uses signed weights and the stored quaternion signs share a reference.
    let mut result = [0.0; N];
    for (sample, &weight) in samples.iter().zip(weights) {
        if weight != 0.0 {
            for (sum, &v) in result.iter_mut().zip(channel(sample)?) {
                *sum = weight.mul_add(v, *sum);
            }
        }
    }
    Some(result)
}

fn unit(q: [f32; 4]) -> Option<[f32; 4]> {
    let length = q.iter().map(|v| v * v).sum::<f32>().sqrt();
    (length.is_finite() && length > f32::EPSILON).then(|| q.map(|v| v / length))
}

#[cfg(test)]
#[path = "aim_tests.rs"]
mod tests;
