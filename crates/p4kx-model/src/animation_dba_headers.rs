// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use super::{DecodedDatabase, SkippedAnimation, layout};
use crate::animation_read::{
    AnimationChunk, MAX_ANIMATION_KEYS, MAX_DATABASE_KEYS, TrackPositions, check_budget,
    declared_keys, listed_tracks, stem,
};
use crate::{
    AnimationClipCoordinates, AnimationError, AnimationHeader, PositionedAnimationHeader,
    UnreadClipCoordinates,
};
use p4kx_chunks::ChunkFile;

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
    let layout = layout(file_name, file, Some(MAX_DATABASE_KEYS))?;
    let data = layout.data;
    let observed = positions.then(|| AnimationChunk::observe(file, layout.metadata.index, data));
    let chunks = observed.as_ref();
    let mut headers = DecodedDatabase {
        animations: Vec::with_capacity(layout.blocks.len()),
        skipped: Vec::new(),
        skipped_coordinates: Vec::new(),
        selection: None,
    };
    for (record, block) in layout.records.into_iter().zip(&layout.blocks) {
        let ordinal = record.ordinal;
        let path = String::from_utf8_lossy(record.name.bytes()).into_owned();
        let name = stem(&path).to_owned();
        let path_bytes = record.name.range();
        let read = record.metadata.timing().and_then(|timing| {
            check_budget(declared_keys(data.bytes, block)?, MAX_ANIMATION_KEYS)?;
            let (ids, keys) = listed_tracks(data.bytes, block)?;
            Ok((timing, ids, keys))
        });
        match read {
            Ok((timing, ids, keys)) => {
                let mut header = AnimationHeader::of(name, path, timing);
                header.controller_ids = ids;
                header.keys = keys;
                let coordinates = chunks.map(|chunks| {
                    let timing = record.metadata.position;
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
                headers
                    .skipped
                    .push(SkippedAnimation { name, path, reason });
            }
        }
    }
    Ok(headers)
}
