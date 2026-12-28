// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_chunks::ChunkFile;

use crate::animation::bind_controllers;
use crate::animation_read::{
    AnimationChunk, MAX_ANIMATION_KEYS, TrackPositions, check_budget, corrupt, declared_keys,
    listed_tracks, stem,
};
use crate::{
    Animation, AnimationClipCoordinates, AnimationError, AnimationSource, AnimationTiming, Bone,
    PositionedAnimation, UnreadClipCoordinates,
};

/// What the headers of an animation file say about one animation, read without decoding a key.
///
/// The key counts are the ones the controllers declare; a key format the reader does not know
/// shows only when [`crate::Animation::read_caf`] or [`crate::Dba::read`] decodes the keys.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct AnimationHeader {
    /// The animation's name: the file name or path without folder and extension.
    pub name: String,
    /// The file name or path the animation is stored under.
    pub path: String,
    /// The number of frames per second.
    pub frames_per_second: u16,
    /// The last frame of the animation.
    pub end_frame: u32,
    /// Whether the keys are offsets to be added to another animation instead of poses.
    pub additive: bool,
    /// The controller IDs of the tracks that have keys, in the order of the file.
    pub controller_ids: Vec<u32>,
    /// The number of keys of all tracks.
    pub keys: usize,
}

impl AnimationHeader {
    pub(crate) const fn of(name: String, path: String, record: AnimationTiming) -> Self {
        Self {
            name,
            path,
            frames_per_second: record.frames_per_second,
            end_frame: record.end_frame,
            additive: record.additive,
            controller_ids: Vec::new(),
            keys: 0,
        }
    }

    /// Describes the decoded `animation`.
    #[must_use]
    pub fn of_animation(animation: &Animation) -> Self {
        Self {
            name: animation.name.clone(),
            path: animation.path.clone(),
            frames_per_second: animation.frames_per_second,
            end_frame: animation.end_frame,
            additive: animation.additive,
            controller_ids: animation
                .tracks
                .iter()
                .map(|track| track.controller_id)
                .collect(),
            keys: animation.key_count(),
        }
    }

    /// Returns the length of the animation in seconds: its end frame over the frame rate, which
    /// is shorter than [`Animation::duration_seconds`] when a key lies after the end frame.
    #[must_use]
    pub fn duration_seconds(&self) -> f32 {
        #[expect(
            clippy::cast_precision_loss,
            reason = "frames are far below the 24 bits an f32 holds exactly"
        )]
        let frames = self.end_frame as f32;
        frames / f32::from(self.frames_per_second.max(1))
    }

    /// Returns how many tracks [`crate::Animation::bind`] would match to a bone of `bones`.
    #[must_use]
    pub fn bound_tracks(&self, bones: &[Bone]) -> usize {
        bind_controllers(bones, self.controller_ids.iter().copied())
            .into_iter()
            .flatten()
            .count()
    }

    /// Reads the header of the `.caf` file `file` named `file_name`, as [`crate::Animation::read_caf`]
    /// reads the animation.
    ///
    /// # Errors
    ///
    /// As [`crate::Animation::read_caf`], except for errors in the keys themselves.
    pub fn read_caf<B: AsRef<[u8]>>(
        file_name: &str,
        file: &ChunkFile<B>,
    ) -> Result<Self, AnimationError> {
        Self::read_caf_projected(file_name, file, false).map(|row| row.header)
    }

    /// Reads the CAF header and its original chunk coordinates without decoding keys.
    ///
    /// # Errors
    /// As [`Self::read_caf`].
    pub fn read_caf_with_positions<B: AsRef<[u8]>>(
        file_name: &str,
        file: &ChunkFile<B>,
    ) -> Result<PositionedAnimationHeader, AnimationError> {
        Self::read_caf_projected(file_name, file, true)
    }

    fn read_caf_projected<B: AsRef<[u8]>>(
        file_name: &str,
        file: &ChunkFile<B>,
        positions: bool,
    ) -> Result<PositionedAnimationHeader, AnimationError> {
        let (source, record) = AnimationSource::timed_caf(file_name, file)?;
        Self::loose_header(file_name, file, source, record, positions, "CafData")
    }

    /// Reads an AIM header and counts its declared keys without decoding samples.
    ///
    /// # Errors
    /// Returns an error for invalid timing, malformed chunks or excessive key counts.
    pub fn read_aim<B: AsRef<[u8]>>(
        file_name: &str,
        file: &ChunkFile<B>,
    ) -> Result<Self, AnimationError> {
        let source = AnimationSource::read_aim(file_name, file)?;
        let timing = source
            .metadata()
            .timing()
            .map_err(|cause| corrupt(file_name, "AimInfo", cause))?;
        Self::loose_header(file_name, file, source, timing, false, "AimData").map(|row| row.header)
    }

    fn loose_header<B: AsRef<[u8]>>(
        file_name: &str,
        file: &ChunkFile<B>,
        source: AnimationSource<'_>,
        record: AnimationTiming,
        positions: bool,
        chunk: &'static str,
    ) -> Result<PositionedAnimationHeader, AnimationError> {
        let info = source.metadata();
        let data = source.key_pool();
        let block = source.block;
        let (ids, keys) = declared_keys(data.bytes, &block)
            .and_then(|count| {
                check_budget(count, MAX_ANIMATION_KEYS)?;
                listed_tracks(data.bytes, &block)
            })
            .map_err(|source| corrupt(file_name, chunk, source))?;
        let mut header = Self::of(stem(file_name).to_owned(), file_name.to_owned(), record);
        header.controller_ids = ids;
        header.keys = keys;
        let coordinates = positions.then(|| {
            TrackPositions::default()
                .project(
                    AnimationChunk::observe(file, info.chunk_index(), data),
                    info.timing_coordinates(),
                    None,
                    data,
                    &block,
                )
                .1
        });
        Ok(PositionedAnimationHeader {
            header,
            ordinal: 0,
            coordinates,
        })
    }
}

/// A listed animation and its original clip position.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct PositionedAnimationHeader {
    pub(crate) header: AnimationHeader,
    pub(crate) ordinal: usize,
    pub(crate) coordinates: Option<AnimationClipCoordinates>,
}

impl PositionedAnimationHeader {
    /// Describes a decoded clip while retaining its position.
    #[must_use]
    pub fn of_animation(animation: &PositionedAnimation) -> Self {
        Self {
            header: AnimationHeader::of_animation(animation.animation()),
            ordinal: animation.clip_ordinal(),
            coordinates: animation.coordinates().cloned(),
        }
    }

    /// Returns the listed header.
    #[must_use]
    pub const fn header(&self) -> &AnimationHeader {
        &self.header
    }

    /// Returns the listed header and its selected clip coordinates.
    #[must_use]
    pub fn into_parts(self) -> (AnimationHeader, usize, Option<AnimationClipCoordinates>) {
        (self.header, self.ordinal, self.coordinates)
    }

    /// Returns the flag coordinates when the clip has additive keys.
    #[must_use]
    pub fn additive_rejection(&self) -> Option<UnreadClipCoordinates> {
        self.coordinates
            .as_ref()
            .filter(|_| self.header.additive)
            .map(|clip| UnreadClipCoordinates::additive(self.ordinal, clip))
    }
}
