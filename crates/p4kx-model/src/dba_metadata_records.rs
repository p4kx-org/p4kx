// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::iter::{Enumerate, FusedIterator};
use std::slice::ChunksExact;

use p4kx_chunks::{ChunkFile, ivo};
use p4kx_foundation::ByteReader;

use crate::animation_read::{RecordLayout, corrupt};
use crate::animation_source::SourceChunk;
use crate::reader::to_usize;
use crate::{AnimationError, AnimationMetadata, CorruptAnimation, DbaAnimationName};

const COMPACT: u32 = 0x901;
const STANDARD: u32 = 0x902;

/// One declared DBA clip name and metadata record in physical order.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct DbaMetadataRecord<'a> {
    /// Original zero-based ordinal in the metadata records and name table.
    pub ordinal: usize,
    /// Exact bytes and position of the corresponding metadata record.
    pub metadata: AnimationMetadata<'a>,
    /// Exact bytes and position of the corresponding name.
    pub name: DbaAnimationName<'a>,
}

/// The declared records of a DBA, independent of its controller data.
pub struct DbaMetadataRecords<'a> {
    file_name: &'a str,
    metadata: SourceChunk<'a>,
    layout: RecordLayout,
    record_at: u64,
    records: Enumerate<ChunksExact<'a, u8>>,
    count: usize,
    names: &'a [u8],
    name_at: u64,
    failed: bool,
}

impl<'a> DbaMetadataRecords<'a> {
    /// Opens only the versioned metadata chunk of a DBA.
    ///
    /// # Errors
    ///
    /// Returns an error for a missing, unsupported or truncated metadata record table.
    pub fn read<B: AsRef<[u8]>>(
        file_name: &'a str,
        file: &'a ChunkFile<B>,
    ) -> Result<Self, AnimationError> {
        Self::from_chunk(file_name, Self::chunk(file_name, file)?)
    }

    pub(crate) fn chunk<B: AsRef<[u8]>>(
        file_name: &str,
        file: &'a ChunkFile<B>,
    ) -> Result<SourceChunk<'a>, AnimationError> {
        SourceChunk::read(
            file_name,
            file,
            ivo::DBA_METADATA,
            &[COMPACT, STANDARD],
            "DbaMetadata",
        )
    }

    pub(crate) fn from_chunk(
        file_name: &'a str,
        metadata: SourceChunk<'a>,
    ) -> Result<Self, AnimationError> {
        let (layout, prefix) = if metadata.version == COMPACT {
            (RecordLayout::Dba901, 4)
        } else {
            (RecordLayout::CafOrDba902, 8)
        };
        let fail = |error| corrupt(file_name, "DbaMetadata", CorruptAnimation::from(error));
        let mut reader = ByteReader::new(metadata.bytes);
        let count = to_usize(reader.read_u32().map_err(fail)?);
        reader.skip(prefix - size_of::<u32>()).map_err(fail)?;
        let records = reader
            .read_bytes(count.saturating_mul(layout.len()))
            .map_err(fail)?;
        let names = reader.read_bytes(reader.remaining()).map_err(fail)?;
        let record_at = metadata.at + prefix as u64;
        let name_at = record_at + records.len() as u64;
        Ok(Self {
            file_name,
            metadata,
            layout,
            record_at,
            records: records.chunks_exact(layout.len()).enumerate(),
            count,
            names,
            name_at,
            failed: false,
        })
    }

    fn record(
        &mut self,
        ordinal: usize,
        record: &'a [u8],
    ) -> Result<DbaMetadataRecord<'a>, AnimationError> {
        let fail = |source| corrupt(self.file_name, "DbaMetadata", source);
        let mut parts = self.names.splitn(2, |&byte| byte == 0);
        let (Some(name), Some(remaining)) = (parts.next(), parts.next()) else {
            return Err(fail(CorruptAnimation::Names {
                animations: self.count,
            }));
        };
        let metadata = AnimationMetadata::of(
            self.metadata.index,
            self.layout.at(self.record_at),
            self.metadata.version,
            record,
        )
        .map_err(fail)?;
        self.record_at = metadata.range().end;
        let name = DbaAnimationName::of(self.name_at, name);
        self.names = remaining;
        self.name_at = name.range().end;
        Ok(DbaMetadataRecord {
            ordinal,
            metadata,
            name,
        })
    }
}

impl<'a> Iterator for DbaMetadataRecords<'a> {
    type Item = Result<DbaMetadataRecord<'a>, AnimationError>;

    /// Advances one declaration, stopping after an unterminated name.
    fn next(&mut self) -> Option<Self::Item> {
        if self.failed {
            return None;
        }
        let (ordinal, record) = self.records.next()?;
        let record = self.record(ordinal, record);
        self.failed = record.is_err();
        Some(record)
    }
}

impl FusedIterator for DbaMetadataRecords<'_> {}
