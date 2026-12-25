// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ffi::CStr;
use std::io;
use std::num::NonZeroU64;

#[cfg(test)]
#[path = "directory_v2_tests.rs"]
mod tests;

use p4kx_foundation::ByteReader;

use crate::archive_metadata::ArchiveMetadata;
use crate::directory_v2_trailer::{RECORD_LEN, TRAILER_LEN, Trailer};
use crate::entry::{EntryCrc, stated_sha256};
use crate::format_error::FormatError;
use crate::issue::{Directory, IssueLog, decode_path};
use crate::metadata_range::MetadataRange;
use crate::source::Source;
use crate::{DosTimestamp, Entry, EntryIssue, EntryMetadata};

const RECORDS_PER_BLOCK: usize = 8192;
const RECORD_SIGNATURE_LEN: usize = 128;
const RECORD_SHA256_LEN: usize = 32;

/// Reads the Entries of a v2 Archive from its trailer, directory records and name table, refusing
/// more than `max_entries` before the directory is read.
pub(crate) fn read_entries(
    source: &Source,
    max_entries: Option<u64>,
) -> Result<Directory, FormatError> {
    let trailer_offset = source
        .len()
        .checked_sub(TRAILER_LEN as u64)
        .ok_or_else(|| FormatError::corrupt(0, "v2 trailer is cut off"))?;
    let trailer = Trailer::read(source, trailer_offset, max_entries)?;
    let directory_size = range_size(
        trailer.directory_offset,
        trailer.directory_size()?,
        trailer_offset,
        "central directory",
    )?;
    DirectoryBlocks::new(source, trailer.directory_offset, directory_size).read(
        source,
        trailer,
        trailer_offset,
    )
}

struct DirectoryBlocks<'a> {
    source: &'a Source,
    offset: u64,
    remaining: usize,
    buffer: Vec<u8>,
}

impl<'a> DirectoryBlocks<'a> {
    fn new(source: &'a Source, offset: u64, size: usize) -> Self {
        Self {
            source,
            offset,
            remaining: size,
            buffer: vec![0; size.min(RECORDS_PER_BLOCK * RECORD_LEN)],
        }
    }

    fn advance(&mut self) -> io::Result<()> {
        // A failed directory read is terminal, even while draining a parse error.
        let remaining = std::mem::take(&mut self.remaining);
        self.buffer.truncate(remaining);
        self.source.read_into(self.offset, &mut self.buffer)?;
        self.remaining = remaining - self.buffer.len();
        self.offset += self.buffer.len() as u64;
        Ok(())
    }

    fn read(
        mut self,
        source: &Source,
        trailer: Trailer,
        trailer_offset: u64,
    ) -> Result<Directory, FormatError> {
        self.advance()?;
        let result = parse_directory(source, trailer, trailer_offset, &mut self);
        // Directory I/O takes precedence over name, progress and record errors.
        while self.remaining != 0 {
            self.advance()?;
        }
        result
    }
}

fn parse_directory(
    source: &Source,
    trailer: Trailer,
    trailer_offset: u64,
    blocks: &mut DirectoryBlocks<'_>,
) -> Result<Directory, FormatError> {
    let names_size = range_size(
        trailer.names_offset,
        trailer.names_size()?,
        trailer_offset,
        "name table",
    )?;
    let names = source.read_at(trailer.names_offset, names_size)?;
    let mut entries = Vec::with_capacity((blocks.buffer.len() + blocks.remaining) / RECORD_LEN);
    let mut log = IssueLog::default();
    let data_limit = trailer.payload_end;
    let progress = trailer.progress(source)?;
    let mut installed = ByteReader::with_base(&progress, trailer.payload_end);
    let mut record_offset = trailer.directory_offset;
    loop {
        for record in blocks.buffer.as_chunks::<RECORD_LEN>().0 {
            let count_before = log.count;
            let mut entry = parse_record(
                record,
                record_offset,
                &names,
                (entries.len(), data_limit),
                &mut log,
                source.len(),
            )?;
            set_progress(&mut entry, installed.read_u64()?, record_offset)?;
            log.record_empty_folder_issues(&entry, count_before);
            entries.push(entry);
            record_offset += RECORD_LEN as u64;
        }
        if blocks.remaining == 0 {
            break;
        }
        blocks.advance()?;
    }
    Ok(Directory {
        entries,
        log,
        installation_flags: Some(trailer.flags),
        metadata: ArchiveMetadata::v2(source.len(), trailer),
    })
}

fn set_progress(entry: &mut Entry, installed_bytes: u64, offset: u64) -> Result<(), FormatError> {
    if installed_bytes > entry.compressed_size {
        return Err(FormatError::corrupt(
            offset,
            "installed-byte counter exceeds stored size",
        ));
    }
    entry.v2_installed_bytes = installed_bytes;
    Ok(())
}

fn range_size(
    offset: u64,
    size: u64,
    trailer_offset: u64,
    what: &str,
) -> Result<usize, FormatError> {
    if offset
        .checked_add(size)
        .is_none_or(|end| end > trailer_offset)
    {
        return Err(FormatError::corrupt(
            trailer_offset,
            format!("{what} lies outside the file"),
        ));
    }
    usize::try_from(size)
        .map_err(|_| FormatError::corrupt(offset, format!("{what} does not fit into memory")))
}

/// Parses the record at file `offset`; `at` is the Entry's position and the offset of the central
/// directory or the name table, whichever comes first, which its data must end before.
fn parse_record(
    record: &[u8],
    offset: u64,
    names: &[u8],
    at: (usize, u64),
    log: &mut IssueLog,
    source_len: u64,
) -> Result<Entry, FormatError> {
    let (index, data_limit) = at;
    let mut reader = ByteReader::with_base(record, offset);
    let method = reader.read_u16()?;
    let time = reader.read_u16()?;
    let date = reader.read_u16()?;
    let crc32c = reader.read_u32()?;
    let compressed_size = reader.read_u64()?;
    let uncompressed_size = reader.read_u64()?;
    let data_offset = reader.read_u64()?;
    let name_offset = reader.read_u64()?;
    reader.skip(RECORD_SIGNATURE_LEN)?;
    let encryption_offset = reader.offset();
    let encryption = reader.read_u16()?;
    let sha256 = stated_sha256(reader.read_bytes(RECORD_SHA256_LEN)?);
    let position = u64::try_from(index)
        .ok()
        .and_then(|ordinal| ordinal.checked_add(1))
        .and_then(NonZeroU64::new)
        .ok_or_else(|| FormatError::corrupt(offset, "v2 record ordinal exceeds u64"))?;
    if data_offset
        .checked_add(compressed_size)
        .is_none_or(|end| end > data_limit)
        || encryption > 1
    {
        record_defects(
            log,
            index,
            (data_offset, compressed_size, data_limit),
            encryption,
        );
    }
    Ok(Entry {
        metadata: EntryMetadata::from_v2(
            DosTimestamp::new(date, time),
            method,
            position,
            encryption,
            encryption_offset,
            MetadataRange::checked(offset, RECORD_LEN as u64, source_len)?,
        ),
        path: read_name(names, name_offset, offset, index, log)?,
        compressed_size,
        uncompressed_size,
        checksum: EntryCrc::Crc32c(crc32c),
        sha256,
        data_offset,
        index: u32::try_from(index).unwrap_or(u32::MAX),
        encrypted: encryption != 0,
        v2_installed_bytes: 0,
    })
}

#[cold]
#[inline(never)]
fn record_defects(log: &mut IssueLog, index: usize, data: (u64, u64, u64), encryption: u16) {
    let (data_offset, compressed_size, data_limit) = data;
    if data_offset
        .checked_add(compressed_size)
        .is_none_or(|end| end > data_limit)
    {
        log.record(index, EntryIssue::DataOutsideFile);
    }
    if encryption > 1 {
        log.record(index, EntryIssue::UnknownEncryption { value: encryption });
    }
}

fn read_name(
    names: &[u8],
    name_offset: u64,
    record_offset: u64,
    index: usize,
    log: &mut IssueLog,
) -> Result<Box<str>, FormatError> {
    let name = usize::try_from(name_offset)
        .ok()
        .and_then(|start| names.get(start..))
        .ok_or_else(|| {
            FormatError::corrupt(record_offset, "Entry path lies outside the name table")
        })?;
    let name = CStr::from_bytes_until_nul(name)
        .map_err(|_| FormatError::corrupt(record_offset, "Entry path is not terminated"))?
        .to_bytes();
    if name.is_empty() {
        return Err(FormatError::corrupt(record_offset, "Entry path is empty"));
    }
    let path = decode_path(name, index, log);
    Ok(if path.contains('/') {
        path.replace('/', "\\").into_boxed_str()
    } else {
        path.into()
    })
}
