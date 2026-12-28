// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ops::Range;

use p4kx_chunks::{ChunkFile, ChunkType, ivo};
use p4kx_foundation::{ByteReader, ParseError};

use crate::animation_dba::PREFIX_LEN;
use crate::animation_read::{
    ANIM_INFO_VERSION, AnimationChunk, AnimationTimingCoordinates, Block, CAF_DATA_VERSION,
    CAF_SIGNATURE, RECORD_LEN, RecordLayout, animation_chunk, controllers, corrupt, read_block,
};
use crate::{AnimationController, AnimationError, CorruptAnimation};

/// The interpreted timing fields of an animation metadata record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct AnimationTiming {
    /// The source frame rate.
    pub frames_per_second: u16,
    /// The declared last frame.
    pub end_frame: u32,
    /// Whether the source declares additive keys.
    pub additive: bool,
}

/// A DBA clip name and its position in the source file.
#[derive(Debug, Clone, Copy)]
pub struct DbaAnimationName<'a> {
    at: u64,
    bytes: &'a [u8],
}

impl<'a> DbaAnimationName<'a> {
    pub(crate) const fn of(at: u64, bytes: &'a [u8]) -> Self {
        Self { at, bytes }
    }

    /// Returns the name bytes without the NUL terminator.
    #[must_use]
    pub const fn bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// Returns the end-exclusive interval of the name and its NUL terminator.
    #[must_use]
    pub const fn range(&self) -> Range<u64> {
        self.at..self.at + self.bytes.len() as u64 + 1
    }
}

/// The original animation metadata and its enclosing chunk version.
#[derive(Debug, Clone, Copy)]
pub struct AnimationMetadata<'a> {
    chunk_index: usize,
    pub(crate) position: AnimationTimingCoordinates,
    version: u32,
    bytes: &'a [u8],
    flags: u32,
}

impl<'a> AnimationMetadata<'a> {
    pub(crate) fn of(
        chunk_index: usize,
        position: AnimationTimingCoordinates,
        version: u32,
        bytes: &'a [u8],
    ) -> Result<Self, CorruptAnimation> {
        Ok(Self {
            chunk_index,
            position,
            version,
            bytes,
            flags: ByteReader::new(bytes).read_u32()?,
        })
    }

    /// Reads the CAF's original metadata record independently of controller data.
    ///
    /// # Errors
    /// Returns an error for a missing, unsupported or truncated metadata chunk.
    pub fn read_caf<B: AsRef<[u8]>>(
        file_name: &str,
        file: &'a ChunkFile<B>,
    ) -> Result<Self, AnimationError> {
        let metadata = SourceChunk::read(
            file_name,
            file,
            ivo::ANIM_INFO,
            &[ANIM_INFO_VERSION],
            "AnimInfo",
        )?;
        let record = metadata
            .prefix::<RECORD_LEN>()
            .map_err(|source| corrupt(file_name, "AnimInfo", source))?;
        Self::of(
            metadata.index,
            RecordLayout::CafOrDba902.at(metadata.at),
            metadata.version,
            record,
        )
        .map_err(|source| corrupt(file_name, "AnimInfo", source))
    }

    /// Reads the compact timing record of a loose AIM.
    ///
    /// # Errors
    /// Returns an error for a missing, unsupported or truncated timing chunk.
    pub fn read_aim<B: AsRef<[u8]>>(
        file_name: &str,
        file: &'a ChunkFile<B>,
    ) -> Result<Self, AnimationError> {
        // AIM reuses the skeleton type ID for a compact timing record.
        let metadata = SourceChunk::read(
            file_name,
            file,
            ivo::SKELETON,
            &[ANIM_INFO_VERSION],
            "AimInfo",
        )?;
        let record = metadata
            .prefix::<{ RecordLayout::Aim.len() }>()
            .map_err(|source| corrupt(file_name, "AimInfo", source))?;
        Self::of(
            metadata.index,
            RecordLayout::Aim.at(metadata.at),
            metadata.version,
            record,
        )
        .map_err(|source| corrupt(file_name, "AimInfo", source))
    }

    /// Returns the original metadata record without padding.
    #[must_use]
    pub const fn bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// Returns the end-exclusive metadata interval in the source file.
    #[must_use]
    pub const fn range(&self) -> Range<u64> {
        let start = self.position.flags().start;
        start..start + self.bytes.len() as u64
    }

    /// Returns the source intervals even if a zero frame rate invalidates the timing.
    #[must_use]
    pub const fn timing_coordinates(&self) -> AnimationTimingCoordinates {
        self.position
    }

    /// Returns the original chunk table ordinal.
    #[must_use]
    pub const fn chunk_index(&self) -> usize {
        self.chunk_index
    }

    /// Returns the metadata chunk version.
    #[must_use]
    pub const fn version(&self) -> u32 {
        self.version
    }

    /// Returns all original flag bits.
    #[must_use]
    pub const fn flags(&self) -> u32 {
        self.flags
    }

    /// Reads the frame rate, end frame and additive flag.
    ///
    /// # Errors
    ///
    /// Returns an error if the record declares a zero frame rate.
    pub fn timing(&self) -> Result<AnimationTiming, CorruptAnimation> {
        self.position.layout.read(self.bytes)
    }
}

/// The original metadata and controller table of a loose or database clip.
#[derive(Debug, Clone, Copy)]
pub struct AnimationSource<'a> {
    ordinal: usize,
    metadata: AnimationMetadata<'a>,
    database_name: Option<DbaAnimationName<'a>>,
    data: SourceChunk<'a>,
    pub(crate) block: Block,
}

impl<'a> AnimationSource<'a> {
    pub(crate) const fn of(
        ordinal: usize,
        metadata: AnimationMetadata<'a>,
        database_name: Option<DbaAnimationName<'a>>,
        data: SourceChunk<'a>,
        block: Block,
    ) -> Self {
        Self {
            ordinal,
            metadata,
            database_name,
            data,
            block,
        }
    }

    /// Reads a CAF clip's metadata and controller table.
    ///
    /// # Errors
    ///
    /// Returns an error for missing, unsupported or malformed chunk structure.
    pub fn read_caf<B: AsRef<[u8]>>(
        file_name: &str,
        file: &'a ChunkFile<B>,
    ) -> Result<Self, AnimationError> {
        let metadata = AnimationMetadata::read_caf(file_name, file)?;
        Self::read_loose_data(file_name, file, metadata)
    }

    /// Reads a loose AIM clip with its original controller table.
    ///
    /// # Errors
    /// Returns an error for missing, unsupported or malformed chunks.
    pub fn read_aim<B: AsRef<[u8]>>(
        file_name: &str,
        file: &'a ChunkFile<B>,
    ) -> Result<Self, AnimationError> {
        let metadata = AnimationMetadata::read_aim(file_name, file)?;
        Self::read_loose_data(file_name, file, metadata)
    }

    pub(crate) fn timed_caf<B: AsRef<[u8]>>(
        file_name: &str,
        file: &'a ChunkFile<B>,
    ) -> Result<(Self, AnimationTiming), AnimationError> {
        let metadata = AnimationMetadata::read_caf(file_name, file)?;
        let timing = metadata
            .timing()
            .map_err(|source| corrupt(file_name, "AnimInfo", source))?;
        Ok((Self::read_loose_data(file_name, file, metadata)?, timing))
    }

    pub(crate) const fn key_pool(&self) -> AnimationChunk<'a> {
        self.data.key_pool()
    }

    fn read_loose_data<B: AsRef<[u8]>>(
        file_name: &str,
        file: &'a ChunkFile<B>,
        metadata: AnimationMetadata<'a>,
    ) -> Result<Self, AnimationError> {
        let (kind, name) = match metadata.position.layout {
            RecordLayout::Aim => (ivo::BSHAPES, "AimData"),
            RecordLayout::CafOrDba902 | RecordLayout::Dba901 => (ivo::CAF_DATA, "CafData"),
        };
        let data = SourceChunk::read(file_name, file, kind, &[CAF_DATA_VERSION], name)?;
        let block = read_block(data.bytes, 0, CAF_SIGNATURE)
            .map_err(|err| corrupt(file_name, name, err))?;
        Ok(Self::of(0, metadata, None, data, block))
    }

    /// Returns the zero-based clip ordinal in its source file.
    #[must_use]
    pub const fn ordinal(&self) -> usize {
        self.ordinal
    }

    /// Returns the original metadata record.
    #[must_use]
    pub const fn metadata(&self) -> AnimationMetadata<'a> {
        self.metadata
    }

    /// Returns a DBA clip's original name bytes without the terminating NUL.
    #[must_use]
    pub const fn database_name(&self) -> Option<DbaAnimationName<'a>> {
        self.database_name
    }

    /// Returns the original chunk table ordinal for the controller block.
    #[must_use]
    pub const fn data_chunk_index(&self) -> usize {
        self.data.index
    }

    /// Returns the version of the chunk with the controller block.
    #[must_use]
    pub const fn data_chunk_version(&self) -> u32 {
        self.data.version
    }

    /// Returns the end-exclusive interval of the block header and controller table.
    #[must_use]
    pub const fn controller_block_range(&self) -> Range<u64> {
        self.data.at + self.block.at as u64..self.data.at + self.block.end as u64
    }

    /// Returns the original contiguous table of controller IDs.
    #[must_use]
    pub const fn controller_ids_range(&self) -> Range<u64> {
        let first = self.data.at + self.block.ids_at() as u64;
        first..first + self.block.count as u64 * size_of::<u32>() as u64
    }

    /// Visits the controller entries in authored order, including entries without keys.
    ///
    /// # Errors
    ///
    /// Returns an error if the controller table cannot be read.
    pub fn controllers(
        &self,
    ) -> Result<impl Iterator<Item = AnimationController<'a>> + use<'a>, CorruptAnimation> {
        controllers(self.data.to_end, &self.block, self.data.at)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct SourceChunk<'a> {
    pub(crate) index: usize,
    pub(crate) at: u64,
    pub(crate) version: u32,
    pub(crate) bytes: &'a [u8],
    to_end: &'a [u8],
}

impl<'a> SourceChunk<'a> {
    pub(crate) fn dba_data<B: AsRef<[u8]>>(
        file_name: &str,
        file: &'a ChunkFile<B>,
    ) -> Result<Self, AnimationError> {
        let data = Self::read(file_name, file, ivo::DBA_DATA, &[0x900], "DbaData")?;
        data.prefix::<PREFIX_LEN>()
            .map_err(|source| corrupt(file_name, "DbaData", source))?;
        Ok(data)
    }

    fn prefix<const N: usize>(&self) -> Result<&'a [u8; N], CorruptAnimation> {
        self.bytes.first_chunk().ok_or_else(|| {
            ParseError::UnexpectedEnd {
                offset: self.at,
                needed: N as u64,
                available: self.bytes.len() as u64,
            }
            .into()
        })
    }

    // Controller offsets can address a shared key pool beyond the physical block table.
    pub(crate) const fn key_pool(self) -> AnimationChunk<'a> {
        AnimationChunk {
            bytes: self.to_end,
            offset: self.at,
            index: self.index,
        }
    }

    pub(crate) fn read<B: AsRef<[u8]>>(
        file_name: &str,
        file: &'a ChunkFile<B>,
        kind: ChunkType,
        versions: &[u32],
        name: &'static str,
    ) -> Result<Self, AnimationError> {
        let (index, chunk) = animation_chunk(file_name, file, kind, versions, name)?;
        let missing = || AnimationError::MissingChunk {
            file: file_name.to_owned(),
            chunk: name,
        };
        Ok(Self {
            index,
            at: chunk.offset(),
            version: chunk.version(),
            bytes: file.chunk_data(index).ok_or_else(missing)?,
            to_end: file.chunk_data_to_end(index).ok_or_else(missing)?,
        })
    }
}
