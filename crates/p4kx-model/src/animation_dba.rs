// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_chunks::ChunkFile;

use crate::animation_read::{
    AnimationChunk, Block, MAX_ANIMATION_KEYS, MAX_DATABASE_KEYS, PositionCapture, build,
    check_budget, corrupt, declared_keys, read_block, stem,
};
use crate::animation_source::SourceChunk;
use crate::{
    Animation, AnimationClipCoordinates, AnimationDatabaseSelection, AnimationError,
    CorruptAnimation, DbaHeaderDeclarations, DbaMetadataRecord, DbaMetadataRecords,
    PositionedAnimation, PositionedDba, UnreadClipCoordinates,
};

#[path = "animation_dba_decode.rs"]
mod decode;

#[path = "animation_dba_headers.rs"]
mod headers;

use decode::{DecodedClip, decode_clips};
pub use headers::{DbaHeaders, PositionedDbaHeaders};

pub(crate) const PREFIX_LEN: usize = 4;
pub(crate) const DBA_SIGNATURE: [u8; 4] = *b"#dba";
/// An animation of a `.dba` database that could not be read, with the reason; the other
/// animations of the database are unaffected.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SkippedAnimation {
    /// The animation's name.
    pub name: String,
    /// The path the database lists it under.
    pub path: String,
    /// Why it could not be read.
    pub reason: CorruptAnimation,
}

/// The animations of a `.dba` animation database.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Dba {
    /// The animations that were read, in the database's order.
    pub animations: Vec<Animation>,
    /// The animations that could not be read.
    pub skipped: Vec<SkippedAnimation>,
}

impl Dba {
    /// Reads the animations of the `.dba` file `file` named `file_name`: the blocks of
    /// controllers of its `DbaData` chunk and, from its `DbaMetadata` chunk, the name, frame rate and
    /// end frame of each.
    ///
    /// An animation that cannot be read is left out of [`Self::animations`] and listed in
    /// [`Self::skipped`].
    ///
    /// # Errors
    ///
    /// Returns [`AnimationError::UnsupportedContainer`] for a `CrCh` file,
    /// [`AnimationError::MissingChunk`] and [`AnimationError::UnsupportedVersion`] when a chunk is
    /// absent or has a layout this reader does not know, and [`AnimationError::Corrupt`] when
    /// the metadata or a block header is truncated or malformed or the database declares more
    /// keys than [`MAX_DATABASE_KEYS`].
    pub fn read<B: AsRef<[u8]>>(
        file_name: &str,
        file: &ChunkFile<B>,
    ) -> Result<Self, AnimationError> {
        let decoded = read_projected(
            file_name,
            file,
            |animation, _, _, _| animation,
            PositionCapture::Off,
        )?;
        Ok(Self {
            animations: decoded.animations,
            skipped: decoded.skipped,
        })
    }

    /// Reads a DBA and retains the original decoded clip, track and rejected name positions.
    ///
    /// # Errors
    /// As [`Self::read`].
    pub fn read_with_positions<B: AsRef<[u8]>>(
        file_name: &str,
        file: &ChunkFile<B>,
    ) -> Result<PositionedDba, AnimationError> {
        Self::read_positioned(file_name, file, PositionCapture::Tracks)
    }

    /// Reads a DBA and retains the metadata positions of decoded and skipped clips.
    ///
    /// # Errors
    /// As [`Self::read`].
    pub fn read_with_clip_positions<B: AsRef<[u8]>>(
        file_name: &str,
        file: &ChunkFile<B>,
    ) -> Result<PositionedDba, AnimationError> {
        Self::read_positioned(file_name, file, PositionCapture::Clip)
    }

    fn read_positioned<B: AsRef<[u8]>>(
        file_name: &str,
        file: &ChunkFile<B>,
        capture: PositionCapture,
    ) -> Result<PositionedDba, AnimationError> {
        let decoded = read_projected(file_name, file, PositionedAnimation::new, capture)?;
        Ok(PositionedDba {
            animations: decoded.animations,
            skipped: decoded.skipped,
            skipped_coordinates: decoded.skipped_coordinates,
            selection: decoded.selection,
        })
    }
}

fn read_projected<B: AsRef<[u8]>, T>(
    file_name: &str,
    file: &ChunkFile<B>,
    project: impl Fn(Animation, usize, Vec<usize>, Option<AnimationClipCoordinates>) -> T,
    capture: PositionCapture,
) -> Result<DecodedDatabase<T>, AnimationError> {
    let layout = layout(file_name, file, Some(MAX_DATABASE_KEYS))?;
    let data = layout.data;
    let metadata = layout.metadata;
    let observed = capture
        .includes_metadata()
        .then(|| AnimationChunk::observe(file, metadata.index, data));
    let chunks = observed.as_ref();
    let decoded = decode_clips(&layout, data, capture);
    let mut dba = DecodedDatabase {
        animations: Vec::with_capacity(layout.blocks.len()),
        skipped: Vec::new(),
        skipped_coordinates: Vec::new(),
        selection: chunks.map(|chunks| AnimationDatabaseSelection {
            chunks: Arc::clone(chunks),
            count: metadata.at..metadata.at + size_of::<u32>() as u64,
        }),
    };
    let clips = layout.records.into_iter().zip(&layout.blocks).zip(decoded);
    for ((record, block), result) in clips {
        let ordinal = record.ordinal;
        let path = String::from_utf8_lossy(record.name.bytes()).into_owned();
        let name = stem(&path).to_owned();
        let path_bytes = record.name.range();
        match result {
            Ok(DecodedClip {
                timing,
                tracks,
                positions,
            }) => {
                let (ordinals, coordinates) = chunks.map_or_else(
                    || (Vec::new(), None),
                    |chunks| {
                        let (ordinals, coordinates) = positions.unwrap_or_default().project(
                            Arc::clone(chunks),
                            record.metadata.position,
                            Some(path_bytes),
                            data,
                            block,
                        );
                        (ordinals, Some(coordinates))
                    },
                );
                let animation = build(name, path, timing, tracks);
                dba.animations
                    .push(project(animation, ordinal, ordinals, coordinates));
            }
            Err(reason) => {
                if let Some(chunks) = chunks {
                    dba.skipped_coordinates.push(UnreadClipCoordinates {
                        chunks: Arc::clone(chunks),
                        ordinal,
                        name: Some(path_bytes),
                        flags: None,
                    });
                }
                dba.skipped.push(SkippedAnimation { name, path, reason });
            }
        }
    }
    Ok(dba)
}

struct Layout<'a> {
    metadata: SourceChunk<'a>,
    data: AnimationChunk<'a>,
    records: Vec<DbaMetadataRecord<'a>>,
    blocks: Vec<Block>,
    declarations: DbaHeaderDeclarations,
}

struct DecodedDatabase<T> {
    animations: Vec<T>,
    skipped: Vec<SkippedAnimation>,
    skipped_coordinates: Vec<UnreadClipCoordinates>,
    selection: Option<AnimationDatabaseSelection>,
}

pub(crate) fn read_declarations<B: AsRef<[u8]>>(
    file_name: &str,
    file: &ChunkFile<B>,
) -> Result<DbaHeaderDeclarations, AnimationError> {
    let layout = layout(file_name, file, None)?;
    for record in layout.records {
        record
            .metadata
            .timing()
            .map_err(|source| corrupt(file_name, "DbaMetadata", source))?;
    }
    Ok(layout.declarations)
}

fn layout<'a, B: AsRef<[u8]>>(
    file_name: &'a str,
    file: &'a ChunkFile<B>,
    key_budget: Option<u64>,
) -> Result<Layout<'a>, AnimationError> {
    let metadata = DbaMetadataRecords::chunk(file_name, file)?;
    let data = SourceChunk::dba_data(file_name, file)?;
    let records =
        DbaMetadataRecords::from_chunk(file_name, metadata)?.collect::<Result<Vec<_>, _>>()?;
    let count = records.len();
    let in_data = |source| corrupt(file_name, "DbaData", source);
    let mut blocks = Vec::with_capacity(count);
    let mut position = PREFIX_LEN;
    let mut keys = 0_u64;
    let mut clips_over_preview_budget = 0;
    for _ in 0..count {
        let block = read_block(data.bytes, position, DBA_SIGNATURE).map_err(in_data)?;
        let clip_keys = declared_keys(data.bytes, &block).map_err(in_data)?;
        keys = keys
            .checked_add(clip_keys)
            .ok_or_else(|| in_data(CorruptAnimation::DeclaredKeyCountOverflow))?;
        if let Some(limit) = key_budget {
            check_budget(keys, limit).map_err(in_data)?;
        }
        clips_over_preview_budget += u64::from(clip_keys > MAX_ANIMATION_KEYS);
        position = block.end;
        blocks.push(block);
    }
    Ok(Layout {
        records,
        metadata,
        data: data.key_pool(),
        blocks,
        declarations: DbaHeaderDeclarations {
            clips: count as u64,
            keys,
            clips_over_preview_budget,
        },
    })
}
