// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::num::NonZeroU32;

use p4kx_foundation::ByteReader;

use crate::central_directory::CENTRAL_HEADER_LEN;
use crate::entry::DataStart;
use crate::format_error::FormatError;
use crate::source::Source;
use crate::{Checksum, Entry};

const LOCAL_HEADER_SIGNATURE: u32 = 0x0403_4B50;
const LOCAL_HEADER_CIG_SIGNATURE: u32 = 0x1403_4B50;
const LOCAL_HEADER_LEN: usize = 30;
const DOS_TIMESTAMP_LEN: usize = 4;
const LOCAL_FLAGS_OFFSET: u64 = 6;
const ZIP_STORE: u16 = 0;
const ZIP_DEFLATE: u16 = 8;
const ZIP_VERSION_10: u16 = 10;
const ZIP_VERSION_20: u16 = 20;

/// Checks the local header and the extent of the stored data.
pub(crate) fn data_offset(source: &Source, entry: &Entry) -> Result<u64, FormatError> {
    extent(source, entry, None).map(|(start, _)| start)
}

/// Retains the matching local flag coordinate only for an ordinary nested ZIP.
pub(crate) fn admit(
    source: &Source,
    entry: &mut Entry,
    directory: Option<u64>,
) -> Result<u64, FormatError> {
    let (start, flags) = extent(source, entry, directory)?;
    if let Some(flags) = flags {
        entry.metadata.retain_zip_flags_offset(flags);
    }
    Ok(start)
}

fn extent(
    source: &Source,
    entry: &Entry,
    directory: Option<u64>,
) -> Result<(u64, Option<NonZeroU32>), FormatError> {
    let (start, flags) = match entry.data() {
        DataStart::LocalHeader(offset) => local_header(source, entry, offset, directory)?,
        DataStart::Direct(offset) => (offset, None),
    };
    if !fits(source, start, entry.compressed_size) {
        return Err(FormatError::corrupt(
            entry.data_offset,
            "Entry data lies outside the file",
        ));
    }
    Ok((start, flags))
}

fn local_header(
    source: &Source,
    entry: &Entry,
    offset: u64,
    directory: Option<u64>,
) -> Result<(u64, Option<NonZeroU32>), FormatError> {
    if !fits(source, offset, LOCAL_HEADER_LEN as u64) {
        return Err(FormatError::corrupt(
            offset,
            "local header lies outside the file",
        ));
    }
    let paired = directory.is_some_and(|end| standard_member(entry, end));
    let bytes = LOCAL_HEADER_LEN + if paired { entry.path().len() } else { 0 };
    let header = source.read_at(offset, bytes)?;
    let mut reader = ByteReader::with_base(&header, offset);
    let signature = reader.read_u32()?;
    if signature != LOCAL_HEADER_SIGNATURE && signature != LOCAL_HEADER_CIG_SIGNATURE {
        return Err(FormatError::corrupt(
            offset,
            "local header signature missing",
        ));
    }
    let version = reader.read_u16()?;
    let flags = reader.read_u16()?;
    let method = reader.read_u16()?;
    reader.skip(DOS_TIMESTAMP_LEN)?;
    let checksum = reader.read_u32()?;
    let compressed = reader.read_u32()?;
    let uncompressed = reader.read_u32()?;
    let name_len = reader.read_u16()?;
    let extra_len = reader.read_u16()?;
    let start = offset + LOCAL_HEADER_LEN as u64 + u64::from(name_len) + u64::from(extra_len);
    let matched = paired
        && signature == LOCAL_HEADER_SIGNATURE
        && matches!(version, ZIP_VERSION_10 | ZIP_VERSION_20)
        && flags == 0
        && method == entry.metadata().raw_compression_method()
        && Checksum::Crc32(checksum) == entry.checksum()
        && u64::from(compressed) == entry.compressed_size()
        && u64::from(uncompressed) == entry.uncompressed_size()
        && extra_len == 0
        && usize::from(name_len) == entry.path().len()
        && matching_name(entry.path(), reader.read_bytes(usize::from(name_len))?);
    let proof = if matched {
        u32::try_from(offset + LOCAL_FLAGS_OFFSET)
            .ok()
            .and_then(NonZeroU32::new)
    } else {
        None
    };
    Ok((start, proof))
}

// Some Container writers use ZIP separators centrally and Archive separators locally.
fn matching_name(central: &str, local: &[u8]) -> bool {
    if central.as_bytes() == local {
        return true;
    }
    !central.contains(['\\', ':'])
        && !central.chars().any(char::is_control)
        && central
            .split('/')
            .all(|part| !matches!(part, "" | "." | ".."))
        && central
            .as_bytes()
            .split(|&byte| byte == b'/')
            .eq(local.split(|&byte| byte == b'\\'))
}

// Both ZIP header words are required. No optional fields, descriptors or ZIP64 markers.
fn standard_member(entry: &Entry, directory: u64) -> bool {
    let metadata = entry.metadata();
    let Some(header) = metadata.zip_header() else {
        return false;
    };
    let name = entry.path();
    let expected = (LOCAL_HEADER_LEN + name.len()) as u64;
    header.general_purpose_flags() == 0
        && header.disk_start() == 0
        && matches!(header.raw_version_needed(), ZIP_VERSION_10 | ZIP_VERSION_20)
        && matches!(metadata.raw_compression_method(), ZIP_STORE | ZIP_DEFLATE)
        && metadata.encryption_declarations().iter().next().is_none()
        && !entry.is_encrypted()
        && !name.is_empty()
        && !name.contains(['\0', char::REPLACEMENT_CHARACTER])
        && metadata.record_range().len() == (CENTRAL_HEADER_LEN + name.len()) as u64
        && entry.compressed_size() < u64::from(u32::MAX)
        && entry.uncompressed_size() < u64::from(u32::MAX)
        && entry
            .data_offset
            .checked_add(expected)
            .and_then(|start| start.checked_add(entry.compressed_size()))
            .is_some_and(|end| end <= directory)
}

fn fits(source: &Source, offset: u64, len: u64) -> bool {
    offset
        .checked_add(len)
        .is_some_and(|end| end <= source.len())
}
