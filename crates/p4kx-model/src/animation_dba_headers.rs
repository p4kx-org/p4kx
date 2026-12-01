// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_chunks::{ChunkFile, ivo};

use super::{
    ChunkFailure, DBA_DATA_VERSION, DBA_METADATA_VERSION, DecodedDatabase, Layout,
    METADATA_HEADER_LEN, SkippedAnimation, layout,
};
use crate::animation_read::{
    AnimationChunk, MAX_ANIMATION_KEYS, MAX_DATABASE_KEYS, RECORD_LEN, TrackPositions,
    check_budget, corrupt, declared_keys, listed_tracks, read_record, stem,
};
use crate::{
    AnimationClipCoordinates, AnimationError, AnimationHeader, PositionedAnimationHeader,
    UnreadClipCoordinates,
};

/// The headers of the animations of a DBA animation database.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct DbaHeaders {
    /// The animations whose headers were read, in the database's order.
    pub animations: Vec<AnimationHeader>,
    /// The animations whose record or block header is unusable.
    pub skipped: Vec<SkippedAnimation>,
}

/// The listed DBA clips and their original physical positions.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct PositionedDbaHeaders {
    /// The readable headers in their original order.
    pub animations: Vec<PositionedAnimationHeader>,
    /// The animations whose record or block header is unusable.
    pub skipped: Vec<SkippedAnimation>,
    /// The original positions of the skipped clips, in step with `skipped`.
    pub skipped_coordinates: Vec<UnreadClipCoordinates>,
}

impl DbaHeaders {
    /// Reads the headers of the named DBA without decoding a key.
    ///
    /// # Errors
    /// As [`crate::Dba::read`], except for errors in the keys themselves.
    pub fn read<B: AsRef<[u8]>>(
        file_name: &str,
        file: &ChunkFile<B>,
    ) -> Result<Self, AnimationError> {
        let read = read_projected(file_name, file, false, |header, _, _| header)?;
        Ok(Self {
            animations: read.animations,
            skipped: read.skipped,
        })
    }

    /// Reads the DBA headers and their physical positions without decoding keys.
    ///
    /// # Errors
    /// As [`Self::read`].
    pub fn read_with_positions<B: AsRef<[u8]>>(
        file_name: &str,
        file: &ChunkFile<B>,
    ) -> Result<PositionedDbaHeaders, AnimationError> {
        let read = read_projected(file_name, file, true, |header, ordinal, coordinates| {
            PositionedAnimationHeader {
                header,
                ordinal,
                coordinates,
            }
        })?;
        Ok(PositionedDbaHeaders {
            animations: read.animations,
            skipped: read.skipped,
            skipped_coordinates: read.skipped_coordinates,
        })
    }
}

fn read_projected<B: AsRef<[u8]>, T>(
    file_name: &str,
    file: &ChunkFile<B>,
    positions: bool,
    project: impl Fn(AnimationHeader, usize, Option<AnimationClipCoordinates>) -> T,
) -> Result<DecodedDatabase<T>, AnimationError> {
    let metadata = AnimationChunk::read(
        file_name,
        file,
        ivo::DBA_METADATA,
        DBA_METADATA_VERSION,
        "DbaMetadata",
    )?;
    let data = AnimationChunk::read(file_name, file, ivo::DBA_DATA, DBA_DATA_VERSION, "DbaData")?;
    let chunks = positions.then(|| AnimationChunk::observe(file, metadata, data));
    project_headers(metadata, data, chunks.as_ref(), project)
        .map_err(|(chunk, source)| corrupt(file_name, chunk, source))
}

fn project_headers<T>(
    metadata: AnimationChunk<'_>,
    data: AnimationChunk<'_>,
    chunks: Option<&Arc<crate::animation_clip_coordinates::ClipChunks>>,
    project: impl Fn(AnimationHeader, usize, Option<AnimationClipCoordinates>) -> T,
) -> Result<DecodedDatabase<T>, ChunkFailure> {
    let Layout {
        records,
        paths,
        blocks,
        ..
    } = layout(metadata.bytes, data.bytes, Some(MAX_DATABASE_KEYS))?;
    let mut headers = DecodedDatabase {
        animations: Vec::with_capacity(blocks.len()),
        skipped: Vec::new(),
        skipped_coordinates: Vec::new(),
        selection: None,
    };
    let clips = paths
        .into_iter()
        .zip(&blocks)
        .zip(records.as_chunks::<RECORD_LEN>().0);
    for (ordinal, ((path, block), record)) in clips.enumerate() {
        let name = stem(&path.name).to_owned();
        let path_bytes =
            metadata.offset + path.bytes.start as u64..metadata.offset + path.bytes.end as u64;
        let read = read_record(record).and_then(|record| {
            check_budget(declared_keys(data.bytes, block)?, MAX_ANIMATION_KEYS)?;
            let (ids, keys) = listed_tracks(data.bytes, block)?;
            let mut header = AnimationHeader::of(name.clone(), path.name.clone(), record);
            header.controller_ids = ids;
            header.keys = keys;
            Ok(header)
        });
        match read {
            Ok(header) => {
                let coordinates = chunks.map(|chunks| {
                    let timing =
                        metadata.offset + (METADATA_HEADER_LEN + ordinal * RECORD_LEN) as u64;
                    TrackPositions::default()
                        .project(Arc::clone(chunks), timing, Some(path_bytes), data, block)
                        .1
                });
                headers
                    .animations
                    .push(project(header, ordinal, coordinates));
            }
            Err(reason) => {
                if let Some(chunks) = chunks {
                    headers.skipped_coordinates.push(UnreadClipCoordinates {
                        chunks: Arc::clone(chunks),
                        ordinal,
                        name: Some(path_bytes),
                        flags: None,
                    });
                }
                headers.skipped.push(SkippedAnimation {
                    name,
                    path: path.name,
                    reason,
                });
            }
        }
    }
    Ok(headers)
}
