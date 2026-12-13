// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_chunks::{ChunkFile, ivo};
use p4kx_model::{
    AnimationError, CorruptAnimation, Dba, DbaAnimationSources, DbaHeaderDeclarations, DbaHeaders,
    DbaMetadataRecords,
};
use p4kx_testkit::{TestAnimation, TestChunkFile, TestDba, TestTrack};

type TestResult = Result<(), Box<dyn Error>>;

const METADATA: u32 = 0xF735_1608;
const DATA: u32 = 0x194F_BC50;
const RECORD_BYTES: usize = 48;

fn compact_database() -> TestDba {
    let first = TestAnimation::new("a.caf", 23)
        .additive()
        .track(TestTrack::new(7).positions(&[(0, [0.0; 3]), (37, [1.0; 3])]));
    TestDba::new()
        .compact_metadata()
        .pool_after_metadata()
        .animation(first)
}

#[test]
fn compact_records_keep_names_timing_and_key_pool_coordinates() -> TestResult {
    for (database, count) in [
        (compact_database(), 1_u64),
        (
            compact_database().animation(TestAnimation::new("b.caf", 41)),
            2,
        ),
    ] {
        let bytes = database.bytes();
        let file = ChunkFile::parse(bytes.as_slice())?;
        let (_, chunk) = file.chunks_of(ivo::DBA_METADATA).next().ok_or("metadata")?;
        let start = chunk.offset() + 4;
        let names = start + 44 * count;
        let declarations = DbaHeaderDeclarations::read("test.dba", &file)?;
        assert_eq!((declarations.clips, declarations.keys), (count, 2));
        let sources =
            DbaAnimationSources::read("test.dba", &file)?.collect::<Result<Vec<_>, _>>()?;
        let clips = Dba::read_with_positions("test.dba", &file)?;
        let headers = DbaHeaders::read_with_positions("test.dba", &file)?;
        let count = usize::try_from(count)?;
        assert_eq!(sources.len(), count);
        assert_eq!(clips.animations.len(), count);
        assert_eq!(headers.animations.len(), count);
        let entries = sources
            .into_iter()
            .zip(clips.animations)
            .zip(headers.animations);
        for (index, ((source, clip), header)) in entries.enumerate() {
            let first = index == 0;
            let path = if first { "a.caf" } else { "b.caf" };
            let offset = start + 44 * index as u64;
            let name = names + 6 * index as u64;
            let metadata = source.metadata();
            assert_eq!(metadata.version(), 0x901);
            assert_eq!(metadata.range(), offset..offset + 44);
            assert_eq!(
                metadata.bytes().last_chunk::<4>(),
                Some(&3.25_f32.to_le_bytes())
            );
            let raw = source.database_name().ok_or("database name")?;
            assert_eq!(raw.bytes(), path.as_bytes());
            assert_eq!(raw.range(), name..name + 6);
            let animation = clip.animation();
            assert_eq!(animation.path, path);
            assert_eq!(animation.additive, first);
            assert_eq!(animation.frames_per_second, if first { 23 } else { 41 });
            assert_eq!(animation.end_frame, if first { 37 } else { 0 });
            assert_eq!(animation.tracks.len(), usize::from(first));
            let (header, _, positions) = header.into_parts();
            assert_eq!(header, p4kx_model::AnimationHeader::of_animation(animation));
            for coordinates in [clip.coordinates(), positions.as_ref()] {
                let coordinates = coordinates.ok_or("clip coordinates")?;
                assert_eq!(coordinates.flags(), offset..offset + 4);
                assert_eq!(coordinates.frame_rate(), offset + 4..offset + 6);
                assert_eq!(coordinates.end_frame(), offset + 12..offset + 16);
                assert_eq!(coordinates.database_path(), Some(raw.range()));
                assert_eq!(coordinates.database_count(), Some(chunk.offset()..start));
            }
        }
    }
    Ok(())
}

#[test]
fn unknown_versions_and_metadata_crossing_the_chunk_boundary_are_rejected() -> TestResult {
    for (version, length) in [
        (0x903, 56),
        (0x901, 40),
        (0x901, 48),
        (0x902, 48),
        (0x902, 56),
    ] {
        let mut metadata = 1_u32.to_le_bytes().to_vec();
        metadata.resize(length, 1);
        let bytes = TestChunkFile::ivo()
            .chunk(METADATA, version, metadata)
            .chunk(DATA, 0x900, vec![0; 32])
            .bytes();
        let file = ChunkFile::parse(bytes.as_slice())?;
        for error in [
            Dba::read("short.dba", &file).err(),
            DbaHeaders::read("short.dba", &file).err(),
            DbaHeaderDeclarations::read("short.dba", &file).err(),
            DbaMetadataRecords::read("short.dba", &file)
                .and_then(Iterator::collect::<Result<Vec<_>, _>>)
                .err(),
        ] {
            if version == 0x903 {
                assert!(
                    matches!(
                        error,
                        Some(AnimationError::UnsupportedVersion { version: 0x903, .. })
                    ),
                    "unknown DBA version must be rejected"
                );
            } else {
                assert!(
                    matches!(
                        error,
                        Some(AnimationError::Corrupt {
                            chunk: "DbaMetadata",
                            ..
                        })
                    ),
                    "metadata must end within its chunk at version {version:#x}, length {length}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn empty_database_requires_a_complete_data_prefix() -> TestResult {
    let name = "empty.dba";
    for (version, header_len) in [(0x901, 4), (0x902, 8)] {
        for length in 1..=4 {
            // The last chunk ends at EOF without inter-chunk alignment padding.
            let bytes = TestChunkFile::ivo()
                .chunk(METADATA, version, vec![0; header_len])
                .chunk(DATA, 0x900, vec![0; length])
                .bytes();
            let file = ChunkFile::parse(bytes.as_slice())?;
            assert!(DbaMetadataRecords::read(name, &file)?.next().is_none());
            for result in [
                Dba::read(name, &file).map(|db| db.animations.is_empty() && db.skipped.is_empty()),
                DbaHeaders::read(name, &file)
                    .map(|db| db.animations.is_empty() && db.skipped.is_empty()),
                DbaHeaderDeclarations::read(name, &file).map(|db| db.clips == 0),
                DbaAnimationSources::read(name, &file).map(|mut clips| clips.next().is_none()),
            ] {
                if length == 4 {
                    assert!(
                        result?,
                        "empty database with complete prefix at {version:#x}"
                    );
                } else {
                    assert!(
                        matches!(
                            result,
                            Err(AnimationError::Corrupt {
                                chunk: "DbaData",
                                source: CorruptAnimation::Truncated(_),
                                ..
                            })
                        ),
                        "expected truncation for {version:#x} with {length} data bytes"
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn adjacent_bytes_cannot_complete_a_truncated_controller_block() -> TestResult {
    let original = TestDba::new()
        .animation(
            TestAnimation::new("a.caf", 30).track(TestTrack::new(7).positions(&[(0, [1.0; 3])])),
        )
        .bytes();
    let original = ChunkFile::parse(original.as_slice())?;
    let data = original.chunk_data(0).ok_or("data chunk")?;
    let metadata = original.chunk_data(1).ok_or("metadata chunk")?;
    // Keep the contiguous bytes intact while splitting the header, IDs or descriptors.
    for at in [8, 16, 24] {
        let (prefix, suffix) = data.split_at_checked(at).ok_or("controller split")?;
        let bytes = TestChunkFile::ivo()
            .chunk(DATA, 0x900, prefix)
            .chunk(0x1234, 0, suffix)
            .chunk(METADATA, 0x902, metadata)
            .bytes();
        let file = ChunkFile::parse(bytes.as_slice())?;
        let mut sources = DbaAnimationSources::read("split.dba", &file)?;
        for error in [
            sources.next().ok_or("first source")?.err(),
            Dba::read("split.dba", &file).err(),
            DbaHeaders::read("split.dba", &file).err(),
            DbaHeaderDeclarations::read("split.dba", &file).err(),
        ] {
            assert!(
                matches!(
                    error,
                    Some(AnimationError::Corrupt {
                        chunk: "DbaData",
                        ..
                    })
                ),
                "the controller table ends at byte {at} of DbaData"
            );
        }
    }
    Ok(())
}

#[test]
fn metadata_keeps_all_physical_names_when_the_first_controller_block_is_corrupt() -> TestResult {
    let database = TestDba::new()
        .animation(TestAnimation::new("same.caf", 15))
        .animation(TestAnimation::new("same.caf", 60))
        .animation(TestAnimation::new("other.caf", 30))
        .bytes();
    let original = ChunkFile::parse(database.as_slice())?;
    let (chunk_index, metadata) = original
        .chunks_of(ivo::DBA_METADATA)
        .next()
        .ok_or("metadata")?;
    let mut metadata_bytes = original
        .chunk_data(chunk_index)
        .ok_or("metadata bytes")?
        .to_vec();
    let invalid = 8 + 3 * RECORD_BYTES + 2 * b"same.caf\0".len();
    *metadata_bytes.get_mut(invalid).ok_or("third raw name")? = 0xff;
    let bytes = TestChunkFile::ivo()
        .chunk(METADATA, metadata.version(), metadata_bytes.clone())
        .chunk(DATA, 0x900, b"\0\0\0\0bad block".to_vec())
        .bytes();
    let file = ChunkFile::parse(bytes.as_slice())?;
    let mut clips = DbaAnimationSources::read("broken.dba", &file)?;
    assert!(
        matches!(
            clips.next(),
            Some(Err(AnimationError::Corrupt {
                chunk: "DbaData",
                ..
            }))
        ),
        "broken data block is still diagnosed"
    );
    assert!(
        clips.next().is_none(),
        "the source cursor does not guess a new block boundary"
    );
    verify_metadata_rows(&file, &metadata_bytes)
}

fn verify_metadata_rows(file: &ChunkFile<&[u8]>, metadata_bytes: &[u8]) -> TestResult {
    let (chunk_index, chunk) = file
        .chunks_of(ivo::DBA_METADATA)
        .next()
        .ok_or("metadata chunk")?;
    let rows: Vec<_> = DbaMetadataRecords::read("broken.dba", file)?.collect::<Result<_, _>>()?;
    let expected: [(&[u8], u16); 3] = [(b"same.caf", 15), (b"same.caf", 60), (b"\xffther.caf", 30)];
    assert_eq!(rows.len(), expected.len(), "metadata remains complete");
    let mut name_at = chunk.offset() + (8 + expected.len() * RECORD_BYTES) as u64;
    for (ordinal, (row, (name, fps))) in rows.iter().zip(expected).enumerate() {
        assert_eq!(row.ordinal, ordinal, "physical metadata ordinal");
        assert_eq!(row.name.bytes(), name, "exact name bytes at {ordinal}");
        let next = name_at + name.len() as u64 + 1;
        assert_eq!(
            row.name.range(),
            name_at..next,
            "name includes its NUL at {ordinal}"
        );
        name_at = next;
        assert_eq!(
            row.metadata.chunk_index(),
            chunk_index,
            "original chunk index"
        );
        let first = 8 + ordinal * RECORD_BYTES;
        let end = first + RECORD_BYTES;
        assert_eq!(
            row.metadata.range(),
            chunk.offset() + first as u64..chunk.offset() + end as u64,
            "exact record range"
        );
        assert_eq!(
            Some(row.metadata.bytes()),
            metadata_bytes.get(first..end),
            "exact record bytes"
        );
        assert_eq!(
            row.metadata.timing()?.frames_per_second,
            fps,
            "same-name clips retain separate timing"
        );
    }
    Ok(())
}

#[test]
fn an_unterminated_name_keeps_the_proven_prefix_in_a_metadata_only_database() -> TestResult {
    let mut metadata = vec![0; 8 + 2 * RECORD_BYTES];
    *metadata.first_mut().ok_or("record count")? = 2;
    metadata.extend_from_slice(b"first.caf\0unterminated");
    let bytes = TestChunkFile::ivo()
        .chunk(METADATA, 0x902, metadata)
        .bytes();
    let file = ChunkFile::parse(bytes.as_slice())?;
    let mut rows = DbaMetadataRecords::read("metadata-only.dba", &file)?;
    let first = rows.next().ok_or("first metadata record")??;
    assert_eq!(first.ordinal, 0, "first physical record remains reachable");
    assert_eq!(first.name.bytes(), b"first.caf", "terminated prefix name");
    assert!(
        matches!(
            rows.next(),
            Some(Err(AnimationError::Corrupt {
                chunk: "DbaMetadata",
                source: CorruptAnimation::Names { animations: 2 },
                ..
            }))
        ),
        "unterminated tail is diagnosed"
    );
    assert!(
        rows.next().is_none(),
        "the unread name is never reported as a record"
    );
    assert!(
        matches!(
            DbaAnimationSources::read("metadata-only.dba", &file),
            Err(AnimationError::MissingChunk {
                chunk: "DbaData",
                ..
            })
        ),
        "the controller inventory still requires a data chunk"
    );
    Ok(())
}
