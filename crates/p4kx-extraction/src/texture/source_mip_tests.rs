// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::error::Error;

use p4kx_archive::{Checksum, ObservedEntry};
use p4kx_testkit::{ArchiveBuilder, SplitDds, TestEntry, TestTextureFormat};

use crate::source::{EntrySource, OpenOptions, SourceEntry, SourceReader};
use crate::texture_parts::Parts;
use crate::texture_preview_png::input::PreviewInputs;
use crate::{Archive, ExtractionError, SourceUses, Texture};

#[derive(Debug)]
struct AnonymousArchive(Archive);

impl EntrySource for AnonymousArchive {
    fn observed_entry(&self, index: usize) -> Option<ObservedEntry<'_>> {
        EntrySource::observed_entry(&self.0, index)
    }

    fn open(
        &self,
        index: usize,
        options: OpenOptions,
    ) -> Result<SourceReader<'_>, ExtractionError> {
        EntrySource::open(&self.0, index, options)
    }

    fn checksum(&self, index: usize) -> Option<Checksum> {
        EntrySource::checksum(&self.0, index)
    }

    fn raw_path(&self, index: usize) -> Option<&[u8]> {
        EntrySource::raw_path(&self.0, index)
    }

    fn path_of(&self, index: usize) -> Option<&str> {
        EntrySource::path_of(&self.0, index)
    }

    fn members(&self, wanted: &(dyn Fn(&str) -> bool + Sync)) -> Vec<SourceEntry<'_>> {
        self.0
            .entries()
            .iter()
            .filter(|entry| wanted(entry.path()))
            .map(|entry| {
                SourceEntry::new(
                    self,
                    (entry.path(), entry.uncompressed_size()),
                    entry.index(),
                )
            })
            .collect()
    }
}

#[test]
fn an_archive_view_without_a_host_path_keeps_its_observed_entry() -> Result<(), Box<dyn Error>> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("synthetic.p4k");
    let dds = SplitDds::new(TestTextureFormat::LegacyBgra8, 4, 4);
    ArchiveBuilder::new()
        .entry(TestEntry::stored("image.dds", dds.header_bytes()))
        .write_to(&path)?;
    let source = AnonymousArchive(Archive::open_with_key(
        &path,
        Some(p4kx_testkit::test_key()),
    )?);
    assert!(source.archive_path().is_none());
    let header = source
        .members(&|_| true)
        .into_iter()
        .next()
        .ok_or("observed header")?;
    let texture = Texture::from_parts(
        Parts::Source {
            header,
            parts: BTreeMap::new(),
            verify: false,
        },
        None,
    )?;
    let (_, input) = super::read(&texture, 0, None)?;
    let uses = SourceUses::with_compact_use_refs();
    let evidence = PreviewInputs {
        color: input,
        alpha: None,
    }
    .register_image(&uses, 0, 0)?
    .ok_or("image evidence")?;
    let mut contributions = Vec::new();
    evidence.append_pixel_uses(&mut contributions)?;
    let origin = uses.origin(&contributions, evidence.is_complete());
    assert!(
        origin.source_set_complete(),
        "the physical Archive entry remains bound"
    );
    assert_eq!(origin.contains_encrypted_source(), Some(false));
    Ok(())
}
