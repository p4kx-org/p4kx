// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;

use p4kx_testkit::{ArchiveBuilder, SplitDds, TestEntry, TestTextureFormat};
use p4kx_texture::{SiblingReader, TextureError};

use super::{CapturedPart, Capturing, Replay};
use crate::source::SourceEntry;
use crate::texture_parts::Parts;
use crate::{Archive, Exclusion, FolderSource};

type TestResult = Result<(), Box<dyn Error>>;

struct Fixture {
    _folder: tempfile::TempDir,
    path: PathBuf,
    source: FolderSource,
}

impl Fixture {
    fn new() -> Result<Self, Box<dyn Error>> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("part.bin");
        fs::write(&path, b"first")?;
        let source = FolderSource::scan(folder.path(), None)?;
        Ok(Self {
            _folder: folder,
            path,
            source,
        })
    }

    fn parts(&self) -> Result<Parts<'_>, Box<dyn Error>> {
        let selection = self.source.select(None, &Exclusion::default());
        let entry = *selection.entries.first().ok_or("source part")?;
        Ok(Parts::Source {
            header: entry,
            parts: BTreeMap::from([(1, entry)]),
            verify: false,
        })
    }
}

#[test]
fn streamed_archive_capture_preserves_verification_and_stops_on_write_errors() -> TestResult {
    let dir = tempfile::tempdir()?;
    let dds = SplitDds::new(TestTextureFormat::R8, 8, 8).array(6).split(1);
    let header = dds.header_bytes();
    let data = dds.part(1);
    let mut prefix = data.clone();
    *prefix.first_mut().ok_or("first surface")? ^= 1;
    let mut damaged = data.clone();
    *damaged.last_mut().ok_or("last surface")? ^= 1;
    let path = dir.path().join("parts.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::zstd("array.dds.1", data.as_slice()))
        .entry(TestEntry::stored("broken.dds.1", data.as_slice()).with_payload(damaged))
        .entry(TestEntry::stored("prefix.dds.1", data.as_slice()).with_payload(prefix))
        .write_to(&path)?;
    let archive = Archive::open(&path)?;
    assert_eq!(archive.entries().len(), 3);
    for (index, entry) in archive.entries().iter().enumerate() {
        let part = SourceEntry::of_archive(&archive, entry);
        let parts = Parts::Source {
            header: part,
            parts: BTreeMap::from([(1, part)]),
            verify: true,
        };
        let siblings = Capturing {
            parts: &parts,
            capture: Some(RefCell::new(CapturedPart::new(1, Vec::new()))),
            file_reads: None,
        };
        assert!(siblings.can_stream_surfaces());
        let mut output = Vec::new();
        let write = |out: &mut dyn io::Write| {
            p4kx_texture::merge(header.as_slice(), header.len() as u64, &siblings, out)
        };
        let result = write(&mut output);
        if index != 0 {
            assert!(matches!(
                result,
                Err(TextureError::ReadPart { index: 1, .. })
            ));
            continue;
        }
        result?;
        assert_eq!(output, dds.merged_bytes());
        let capture = siblings.capture.as_ref().ok_or("captured part")?;
        assert_eq!(capture.try_borrow()?.data(), data);
        let mut limited = vec![0; dds.header_len()];
        assert!(matches!(
            write(&mut limited.as_mut_slice()),
            Err(TextureError::Write(_))
        ));
        assert_eq!(capture.try_borrow()?.data(), dds.surface_mip(0, 0));
    }
    Ok(())
}

#[test]
fn replay_keeps_the_capture_read_when_the_named_part_changes() -> TestResult {
    let fixture = Fixture::new()?;
    let parts = fixture.parts()?;
    let siblings = Capturing {
        parts: &parts,
        capture: Some(RefCell::new(CapturedPart::new(1, Vec::new()))),
        file_reads: None,
    };
    io::copy(&mut siblings.open_part(1)?, &mut io::sink())?;
    let captured = siblings.capture.ok_or("captured part")?.into_inner();
    let original = captured.origin.as_ref().ok_or("actual capture read")?;
    fs::write(&fixture.path, b"a differently sized replacement")?;
    let observed = RefCell::new(None);
    let replay = Replay {
        parts: &parts,
        captured: Some(&captured),
        file_read: Some(&observed),
    };
    let mut bytes = Vec::new();
    replay.open_part(1)?.read_to_end(&mut bytes)?;
    assert_eq!(bytes, b"first", "the captured bytes are replayed");
    let observed = observed.into_inner().ok_or("replayed observation")?;
    assert!(
        original.is_same_input(&observed),
        "the original read is preserved"
    );
    Ok(())
}

#[test]
fn an_uncaptured_open_cannot_replace_the_capture_observation() -> TestResult {
    let fixture = Fixture::new()?;
    let parts = fixture.parts()?;
    let siblings = Capturing {
        parts: &parts,
        capture: Some(RefCell::new(CapturedPart::new(1, Vec::new()))),
        file_reads: None,
    };
    io::copy(&mut siblings.open_part(1)?, &mut io::sink())?;
    let cell = siblings.capture.as_ref().ok_or("capture state")?;
    let state = cell.borrow_mut();
    let original = state
        .origin
        .as_ref()
        .ok_or("first capture observation")?
        .clone();
    io::copy(&mut siblings.open_part(1)?, &mut io::sink())?;
    drop(state);
    let state = cell.borrow();
    assert!(
        state
            .origin
            .as_ref()
            .is_some_and(|origin| original.is_same_input(origin)),
        "only the reader owning the sink can publish its observation"
    );
    Ok(())
}

#[test]
fn a_changed_part_keeps_its_capture_observation_unbound() -> TestResult {
    let fixture = Fixture::new()?;
    let parts = fixture.parts()?;
    let siblings = Capturing {
        parts: &parts,
        capture: Some(RefCell::new(CapturedPart::new(1, Vec::new()))),
        file_reads: None,
    };
    let mut reader = siblings.open_part(1)?;
    io::copy(&mut reader, &mut io::sink())?;
    fs::write(&fixture.path, b"changed length")?;
    drop(reader);
    let captured = siblings.capture.ok_or("captured bytes")?.into_inner();
    assert_eq!(captured.data(), b"first", "the consumed bytes remain");
    assert!(
        captured.origin.is_none(),
        "the failed stability check cannot bind a read"
    );
    Ok(())
}
