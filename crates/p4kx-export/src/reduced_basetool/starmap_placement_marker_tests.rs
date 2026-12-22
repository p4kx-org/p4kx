// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::io::{self, Write as _};
use std::path::Path;
use std::sync::Arc;

use p4kx_extraction::{Archive, ArchiveWatch, Checksum, SourceEncryption, ZipHeaderMetadata};
use p4kx_testkit::{
    ArchiveBuilder, CryXmlByteOrder, CryXmlSignature, TestContainer, TestElement, TestEntry,
    test_key,
};
use serde_json::{Value, json};

use super::{CHILD, PARENT, ROOT, compare_canonical, database, targets};
use crate::StarmapTraversalBudget;
use crate::build::original_input::test_support::TestResult;
use crate::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession, starmap};
use crate::reduced_basetool::{ReducedError, starmap_placements};
use crate::starmap_index::Index;
use crate::starmap_read;

const FIELDS: [&str; 4] = ["system", "entityName", "placedUnderGuid", "position"];
const TILE: &str = "ObjectContainers/Fixture/tile.socpak";
const ZIP_UTF8_FLAG: u16 = 1 << 11;

#[test]
fn the_complete_selected_route_and_its_header_certify_clear_cells() -> TestResult {
    Fixture::new(Member::Declared)?.check(Some(false), Some(false))
}

#[test]
fn matching_standard_zip_headers_certify_stored_and_deflated_children() -> TestResult {
    for member in [Member::Stored, Member::Deflated] {
        Fixture::new(member)?.check(Some(false), Some(false))?;
    }
    Ok(())
}

#[test]
fn unknown_child_encryption_stays_local_to_its_route() -> TestResult {
    Fixture::new(Member::Undeclared)?.check(Some(false), None)
}

#[test]
fn lossy_child_keeps_sdk_uncertainty_and_prevents_reduced_publication() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let archive = Fixture::new(Member::Lossy)?.open(scratch.path())?;
    for (index, complete, expected) in [(1, true, Some(false)), (2, false, None)] {
        let snapshot = starmap::read_starmap_object_placement(
            &archive,
            index,
            StarmapTraversalBudget::new(),
            None,
        )?;
        let [row] = snapshot.rows.as_slice() else {
            return Err("expected one canonical placement".into());
        };
        assert!(
            row.position().value().is_some(),
            "the placement was selected"
        );
        for origin in [
            row.system().origin(),
            row.entity_name().origin(),
            row.placed_under_guid().origin(),
            row.position().origin(),
        ] {
            assert_eq!(origin.source_set_complete(), complete, "Record {index}");
            assert_eq!(
                origin.contains_encrypted_source(),
                expected,
                "Record {index}"
            );
        }
    }
    let Err(error) = placements(&archive, scratch.path()) else {
        return Err("an incomplete Child origin must block the reduced table".into());
    };
    assert!(
        matches!(
            error.downcast_ref::<ReducedError>(),
            Some(ReducedError::IncompleteScope(starmap_placements::PATH))
        ),
        "expected the reduced placement completeness check, got {error}"
    );
    Ok(())
}

#[test]
fn encrypted_header_or_ancestor_dominates_an_unknown_descriptor() -> TestResult {
    let mut owner = Fixture::new(Member::Undeclared)?;
    owner.database = owner.database.encrypted();
    owner.check(Some(true), Some(true))?;

    let mut route = Fixture::new(Member::Undeclared)?;
    route.root = route.root.encrypted();
    route.check(Some(true), Some(true))?;

    let mut leaf = Fixture::new(Member::Undeclared)?;
    leaf.tile = leaf.tile.encrypted();
    leaf.check(Some(false), Some(true))
}

#[derive(Clone, Copy)]
enum Member {
    Declared,
    Stored,
    Deflated,
    Undeclared,
    Lossy,
}

struct Fixture {
    database: TestEntry,
    root: TestEntry,
    tile: TestEntry,
}

impl Fixture {
    fn new(member: Member) -> TestResult<Self> {
        let root = format!(
            r#"<ObjectContainer><ChildObjectContainers>
            <Child external="1" name="{TILE}" pos="10,20,30" entityName="parent"
                starMapRecord="00000000-0000-0000-0000-{PARENT:012x}"/>
            </ChildObjectContainers></ObjectContainer>"#
        );
        let child = TestElement::new("Child")
            .attribute("pos", "1,2,3")
            .attribute("entityName", "child-name")
            .attribute(
                "starMapRecord",
                format!("00000000-0000-0000-0000-{CHILD:012x}"),
            );
        let terrain = TestElement::new("Entity").attribute("planetRadius", "295000");
        let mut tile = TestElement::new("ObjectContainer")
            .child(TestElement::new("ExposedEntities").child(terrain))
            .child(TestElement::new("ChildObjectContainers").child(child))
            .to_cryxml(CryXmlSignature::CryXmlB, CryXmlByteOrder::Little);
        if matches!(member, Member::Lossy) {
            let name = b"child-name";
            let start = tile
                .windows(name.len())
                .position(|bytes| bytes == name)
                .ok_or("Child name in the string table")?;
            *tile.get_mut(start).ok_or("first name byte")? = u8::MAX;
        }
        let tile = match member {
            Member::Deflated => TestEntry::deflated("tile.xml", tile),
            _ => TestEntry::stored("tile.xml", tile),
        };
        let body = match member {
            Member::Stored | Member::Deflated => TestContainer::new().entry(tile).build(),
            Member::Undeclared => TestContainer::new()
                .with_local_flags(ZIP_UTF8_FLAG)
                .entry(tile)
                .build(),
            Member::Declared | Member::Lossy => declared(tile),
        };
        Ok(Self {
            database: TestEntry::stored("Data/Game2.dcb", database().build()),
            root: TestEntry::stored(ROOT, declared(TestEntry::stored("fixturesystem.xml", root))),
            tile: TestEntry::stored(format!("Data/{TILE}"), body),
        })
    }

    fn open(self, scratch: &Path) -> TestResult<Archive> {
        let path = scratch.join("Data.p4k");
        ArchiveBuilder::new()
            .entry(self.database)
            .entry(self.root)
            .entry(self.tile)
            .write_to(&path)?;
        Ok(Archive::open_with_key(path, Some(test_key()))?)
    }

    fn check(self, parent_marker: Option<bool>, child_marker: Option<bool>) -> TestResult {
        let scratch = tempfile::tempdir()?;
        let archive = self.open(scratch.path())?;
        let table = placements(&archive, scratch.path())?;
        let [parent, child] = rows(&table)? else {
            return Err("expected one parent and one nested placement".into());
        };
        assert_eq!(
            child.pointer("/position/value"),
            Some(&json!([11.0, 22.0, 33.0]))
        );
        assert_eq!(
            child.pointer("/placedUnderGuid/value"),
            parent.pointer("/objectGuid/value")
        );
        assert_eq!(
            parent.pointer("/planetRadius/value"),
            Some(&json!(295_000.0))
        );
        assert_eq!(
            parent.pointer("/planetRadius/containsEncryptedSource"),
            Some(&json!(child_marker))
        );
        assert_eq!(child.pointer("/planetRadius/state"), Some(&json!("absent")));
        for (index, row, expected) in [(1, parent, parent_marker), (2, child, child_marker)] {
            compare_canonical(&archive, index, row)?;
            for field in FIELDS {
                let cell = row.get(field).ok_or("placement cell")?;
                if index == 2 {
                    assert_eq!(cell.get("state"), Some(&json!("present")), "{field}");
                }
                assert_eq!(
                    cell.get("containsEncryptedSource"),
                    Some(&json!(expected)),
                    "{field} on original Record {index}"
                );
            }
        }
        Ok(())
    }
}

fn declared(entry: TestEntry) -> Vec<u8> {
    ArchiveBuilder::v2()
        .entry(entry.with_encryption_field(0))
        .entry(TestEntry::stored("empty.soc", Vec::new()))
        .build()
}

fn placements(archive: &Archive, scratch: &Path) -> TestResult<Value> {
    let session =
        CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let inventory = starmap_placements::collect(
        &parsed,
        &targets(&parsed, None)?,
        StarmapTraversalBudget::new(),
        scratch,
        None,
    )?;
    Ok(serde_json::to_value(inventory.placements)?)
}

fn rows(table: &Value) -> TestResult<&[Value]> {
    table
        .get("rows")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| "placement rows".into())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_placement_markers_account_for_every_system_descriptor() -> TestResult {
    let archive = Archive::open(p4kx_testkit::real_archive_path()?)?;
    let watch = ArchiveWatch::new(&archive);
    let scratch = tempfile::tempdir()?;
    let table = placements(&archive, scratch.path())?;
    let rows = rows(&table)?;
    assert!(!rows.is_empty(), "expected bound placements");
    let roots = system_descriptors(&archive)?;
    let mut output = io::stdout().lock();
    writeln!(
        output,
        "build={} roots={} rows={}",
        archive.build().ok_or("Archive build")?.change_number(),
        roots.len(),
        rows.len()
    )?;
    for field in FIELDS.into_iter().chain(["planetRadius"]) {
        let (mut clear, mut encrypted, mut unknown) = (0, 0, 0);
        for row in rows {
            let cell = row.get(field).ok_or("placement cell")?;
            if cell.get("state").and_then(Value::as_str) != Some("present") {
                continue;
            }
            let name = row
                .pointer("/system/value")
                .and_then(Value::as_str)
                .ok_or("system")?;
            let root = roots.get(name).ok_or("system descriptor")?;
            let marker = cell
                .get("containsEncryptedSource")
                .ok_or("placement marker")?;
            match marker {
                Value::Bool(true) => encrypted += 1,
                Value::Bool(false) => {
                    assert_eq!(*root, SourceEncryption::Unencrypted, "{field}");
                    clear += 1;
                }
                Value::Null => {
                    assert_ne!(*root, SourceEncryption::Encrypted, "{field}");
                    unknown += 1;
                }
                _ => return Err("unexpected placement marker".into()),
            }
        }
        writeln!(
            output,
            "{field} clear={clear} encrypted={encrypted} unknown={unknown}"
        )?;
    }
    watch.check()?;
    Ok(())
}

fn system_descriptors(archive: &Archive) -> TestResult<BTreeMap<Arc<str>, SourceEncryption>> {
    let index = Index::new(archive);
    let mut roots = BTreeMap::new();
    for (name, slot) in index.systems() {
        let root = index.entries.get(slot).ok_or("system root")?;
        let container = archive.open_container(root)?;
        let mut members = starmap_read::named_descriptors(&container, root)?;
        let descriptor = members.next().ok_or("named main descriptor")?;
        assert!(members.next().is_none(), "unique main descriptor");
        assert!(
            matches!(descriptor.checksum(), Checksum::Crc32(_)),
            "descriptor CRC-32"
        );
        let mut reader = container.open_entry_verified(descriptor)?;
        let bytes = io::copy(&mut reader, &mut io::sink())?;
        assert_eq!(
            bytes,
            descriptor.uncompressed_size(),
            "verified descriptor length"
        );
        let metadata = descriptor.metadata();
        let origin = container
            .entry_origin(descriptor)
            .ok_or("descriptor origin")?;
        let flags = metadata
            .zip_header()
            .map(ZipHeaderMetadata::general_purpose_flags);
        let local = metadata.zip_local_flags_offset();
        let declarations = metadata.encryption_declarations().iter().len();
        if local.is_some() {
            assert_eq!(flags, Some(0), "matched ZIP flags");
            assert_eq!(declarations, 0, "ordinary ZIP has no CIG declaration");
            let parent = archive.entry_origin(root).ok_or("system origin")?;
            assert_eq!(
                origin.encryption(),
                parent.encryption(),
                "clear descriptor inherits its container"
            );
        } else if declarations == 0 {
            assert_ne!(
                origin.encryption(),
                SourceEncryption::Unencrypted,
                "missing local proof"
            );
        }
        writeln!(
            io::stdout().lock(),
            "format={:?} zipFlags={flags:?} localFlagsOffset={local:?} declarations={declarations} verifiedBytes={bytes} effective={:?}",
            metadata.record_format(),
            origin.encryption()
        )?;
        roots.insert(name, origin.encryption());
    }
    Ok(roots)
}
