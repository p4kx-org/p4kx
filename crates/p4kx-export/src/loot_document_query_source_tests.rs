// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, DataForgeEntry, EntryIssue, InputScope, OpenOptions, PhysicalSourceKind,
    ProvenanceMode, SourceEncryptionState, SourceInventory, SourceLocation, SourceUseRole,
};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestContainer, TestEntry, TestRecord, TestStruct,
};

use super::{LootDocumentQuery, LootDocumentSelection, read};
use crate::catalog_query_session::CatalogQuerySource;

#[path = "../tests/support/recovered_archive.rs"]
mod damaged_archive;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const ROOT: &str = "Data/ObjectContainers/PU/system/synthetic/syntheticsystem.socpak";
const UNRELATED: &str = "unrelated.bin";

fn fixture(recovered: bool) -> TestResult<(tempfile::TempDir, Archive)> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    let database = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("StarMapObject"))
        .record(TestRecord::new(
            1,
            "StarMapObject",
            "StarMapObject.Health",
            "libs/foundry/records/starmap/pu/system/alpha/health.xml",
        ));
    let container = TestContainer::new()
        .entry(TestEntry::stored(
            "syntheticsystem.xml",
            br#"<ObjectContainer version="14"/>"#,
        ))
        .entry(TestEntry::stored(UNRELATED, b"fixture"));
    let mut bytes = ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .entry(TestEntry::stored(ROOT, container.build()).encrypted())
        .entry(TestEntry::stored(
            "Data/Libs/CosmoTools/LayerRecovery/LayerBackups.xml",
            b"<LayerBackups/>",
        ))
        .build();
    if recovered {
        damaged_archive::remove_directory_record_and_end(&mut bytes)?;
    }
    std::fs::write(&path, bytes)?;
    let options = OpenOptions::new()
        .key(Some(p4kx_testkit::test_key()))
        .recover(recovered);
    let archive = Archive::open_with(&path, options)?;
    assert_eq!(
        archive
            .issues()
            .iter()
            .any(|(_, issue)| matches!(issue, EntryIssue::Recovered)),
        recovered,
        "only the damaged fixture requires directory recovery"
    );
    Ok((folder, archive))
}

fn sources(archive: &Archive, selection: LootDocumentSelection) -> TestResult<SourceInventory> {
    let entry = DataForgeEntry::read(archive)?;
    let forge = entry.open()?;
    let source = CatalogQuerySource::new(&entry, ProvenanceMode::Full);
    Ok(read::run(
        archive,
        source,
        &forge,
        LootDocumentQuery::new(selection),
        None,
    )?
    .source_inventory)
}

#[test]
fn loot_document_outer_absence_observes_only_the_physical_entry_count() -> TestResult {
    for recovered in [false, true] {
        let (_folder, archive) = fixture(recovered)?;
        let inventory = sources(
            &archive,
            LootDocumentSelection::Container {
                container_entry_index: u32::try_from(archive.entries().len())?,
            },
        )?;
        assert!(
            inventory.iter_uses().any(|used| matches!(
                used.location(), SourceLocation::Metadata { field } if field == "entryCount"
            )),
            "the directory entry count is the observed ordinal evidence"
        );
        assert!(
            !inventory.iter_uses().any(|used| matches!(
                used.location(),
                SourceLocation::ArchiveDirectoryPaths { .. }
            )),
            "no path survey is attributed to the ordinal lookup"
        );
    }
    Ok(())
}

#[test]
fn loot_document_nested_absence_observes_the_encrypted_container_count() -> TestResult {
    let (_folder, archive) = fixture(false)?;
    let outer = archive
        .entries()
        .iter()
        .find(|entry| entry.path() == ROOT)
        .ok_or("prepared outer container")?;
    let count = u32::try_from(archive.open_container(outer)?.entries().len())?;
    let inventory = sources(
        &archive,
        LootDocumentSelection::Document {
            container_entry_index: u32::try_from(outer.index())?,
            document_entry_index: count,
        },
    )?;
    let owner = inventory
        .iter_sources()
        .find(|source| {
            matches!(
                source.kind(), PhysicalSourceKind::ArchiveEntry(entry)
                    if source.ancestors().is_empty() && entry.entry_index() == outer.index()
            )
        })
        .ok_or("actual outer directory owner")?;
    assert!(inventory.iter_uses().any(|used| {
        used.source() == owner.id()
            && used.scope() == InputScope::Payload
            && used.role() == SourceUseRole::Selector
            && used.effective_encryption() == SourceEncryptionState::Encrypted
            && matches!(used.location(), SourceLocation::Subresource { namespace, indices, field }
                if namespace == "socArchiveDirectory" && indices.as_slice() == [0, u64::from(count)]
                    && field == "entryCount")
    }), "the admitted count belongs to the selected encrypted container payload");
    Ok(())
}

#[test]
fn loot_document_ineligible_entry_observes_its_original_nested_path() -> TestResult {
    let (_folder, archive) = fixture(false)?;
    let outer = archive
        .entries()
        .iter()
        .find(|entry| entry.path() == ROOT)
        .ok_or("prepared outer container")?;
    let container = archive.open_container(outer)?;
    let inner = container
        .entries()
        .iter()
        .find(|entry| entry.path() == UNRELATED)
        .ok_or("exact nested non-EntXML member")?;
    let inventory = sources(
        &archive,
        LootDocumentSelection::Document {
            container_entry_index: u32::try_from(outer.index())?,
            document_entry_index: u32::try_from(inner.index())?,
        },
    )?;
    let member = inventory.iter_sources().find(|source| matches!(
        source.kind(), PhysicalSourceKind::ArchiveEntry(entry)
            if entry.entry_index() == inner.index() && entry.path().value().is_some_and(|path| path == UNRELATED)
    )).ok_or("selected nested directory entry")?;
    assert!(
        inventory.iter_uses().any(|used| {
            used.source() == member.id()
                && used.scope() == InputScope::ArchiveDirectoryMetadata
                && used.role() == SourceUseRole::Selector
                && matches!(used.location(), SourceLocation::Metadata { field } if field == "path")
        }),
        "the ineligible exact member uses its own original path as selector"
    );
    Ok(())
}
