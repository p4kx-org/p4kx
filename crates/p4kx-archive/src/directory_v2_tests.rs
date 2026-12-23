// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::{self, Read};
use std::path::Path;

use p4kx_testkit::{ArchiveBuilder, TestEntry};

use super::{DirectoryBlocks, RECORD_LEN, RECORDS_PER_BLOCK, Source, TRAILER_LEN, Trailer};
use crate::{Archive, ArchiveError};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn two_blocks() -> Vec<u8> {
    (0..=RECORDS_PER_BLOCK)
        .fold(ArchiveBuilder::v2(), |builder, index| {
            let path = if index >= RECORDS_PER_BLOCK - 1 {
                "Data/duplicate.xml".to_owned()
            } else {
                format!("Data/{index}.xml")
            };
            builder.entry(TestEntry::stored(
                path,
                if index == RECORDS_PER_BLOCK {
                    "last"
                } else {
                    "prior"
                },
            ))
        })
        .build()
}

#[test]
fn duplicate_names_and_progress_survive_a_directory_block_boundary() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    std::fs::write(&path, two_blocks())?;
    let archive = Archive::open(path)?;
    for (index, expected) in [
        (RECORDS_PER_BLOCK - 1, "prior"),
        (RECORDS_PER_BLOCK, "last"),
    ] {
        let entry = archive.entries().get(index).ok_or("missing duplicate")?;
        assert_eq!(entry.path(), r"Data\duplicate.xml");
        assert_eq!(
            entry.installed_bytes(),
            Some(u64::try_from(expected.len())?)
        );
        let mut data = Vec::new();
        archive.open_entry(entry)?.read_to_end(&mut data)?;
        assert_eq!(data, expected.as_bytes());
    }
    Ok(())
}

#[test]
fn later_directory_io_precedes_an_empty_name_and_preserves_the_first_format_error() -> TestResult {
    let mut bytes = two_blocks();
    let offset = u64::try_from(bytes.len() - TRAILER_LEN)?;
    let source = Source::memory(bytes.clone());
    let trailer = Trailer::read(&source, offset, None)?;
    let size = usize::try_from(trailer.directory_size()?)?;
    let name = usize::try_from(trailer.names_offset)?;
    *bytes.get_mut(name).ok_or("first name")? = 0;
    let last = usize::try_from(trailer.payload_end)? + RECORDS_PER_BLOCK * size_of::<u64>();
    bytes
        .get_mut(last..last + size_of::<u64>())
        .ok_or("last progress")?
        .copy_from_slice(&u64::MAX.to_le_bytes());
    let corrupted = Source::memory(bytes);
    let directory = trailer.directory_offset;
    let first_block = corrupted
        .slice(
            0,
            directory + u64::try_from(RECORDS_PER_BLOCK * RECORD_LEN)?,
        )
        .ok_or("directory block")?;
    let read = |records: &Source| {
        DirectoryBlocks::new(records, directory, size)
            .read(&corrupted, trailer, offset)
            .map_err(|error| error.at(Path::new("Data.p4k")))
    };
    assert!(matches!(read(&first_block),
        Err(ArchiveError::Io { source, .. }) if source.kind() == io::ErrorKind::UnexpectedEof));
    assert!(matches!(read(&corrupted),
        Err(ArchiveError::Corrupt { offset, reason, .. }) if offset == directory && reason == "Entry path is empty"));
    Ok(())
}
