// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_archive::{OpenOptions, SourceEncryption};
use p4kx_testkit::{ArchiveBuilder, TestContainer, TestEntry, test_key};

use super::{CONTENT, TestResult, first, open, read_verified, set_zip_flags};

const FLAGS: u64 = 6;
const VERSION: usize = 4;
const METHOD: usize = 8;
const CRC: usize = 14;
const COMPRESSED: usize = 18;
const UNCOMPRESSED: usize = 22;
const NAME: usize = 30;
const LOCAL_VERSION_10: u8 = 10;
const ENCRYPTED: u16 = 1;
const DESCRIPTOR: u16 = 1 << 3;
const STRONG: u16 = 1 << 6;
const MASKED: u16 = 1 << 13;
const UTF8: u16 = 1 << 11;

fn child(
    data: Vec<u8>,
    encrypted_parent: bool,
) -> TestResult<(tempfile::TempDir, p4kx_archive::Archive)> {
    let entry = TestEntry::stored("room.socpak", data);
    let bytes = ArchiveBuilder::new()
        .entry(if encrypted_parent {
            entry.encrypted()
        } else {
            entry
        })
        .build();
    let (directory, archive) = open(&bytes, OpenOptions::new().key(Some(test_key())))?;
    Ok((directory, archive.open_container(first(&archive)?)?))
}

fn change(data: &mut [u8], at: usize, value: u8) -> TestResult {
    *data.get_mut(at).ok_or("ZIP header field")? = value;
    Ok(())
}

#[test]
fn paired_headers_identify_the_stored_member_independently_of_the_parent() -> TestResult {
    let mut bytes = TestContainer::new()
        .entry(TestEntry::deflated("folder/system.xml", CONTENT))
        .entry(TestEntry::stored("other.xml", CONTENT))
        .build();
    change(&mut bytes, VERSION, LOCAL_VERSION_10)?;
    for encrypted in [false, true] {
        let (_dir, archive) = child(bytes.clone(), encrypted)?;
        let mut offsets = Vec::new();
        for entry in archive.entries() {
            let origin = archive.entry_origin(entry).ok_or("member origin")?;
            let observed = archive.observed_entry(entry).ok_or("observed member")?;
            assert_eq!(observed.stored_encryption(), SourceEncryption::Unencrypted);
            assert_eq!(origin.entry().encryption(), observed.stored_encryption());
            assert_eq!(
                origin.encryption(),
                if encrypted {
                    SourceEncryption::Encrypted
                } else {
                    SourceEncryption::Unencrypted
                }
            );
            assert_eq!(entry.metadata().encryption_declarations().iter().len(), 0);
            offsets.push(
                entry
                    .metadata()
                    .zip_local_flags_offset()
                    .ok_or("paired flags")?,
            );
            assert_eq!(read_verified(&archive, entry)?, CONTENT);
        }
        let [first, second] = offsets.as_slice() else {
            return Err("two members".into());
        };
        assert_eq!(*first, FLAGS);
        assert!(second > first);
    }
    Ok(())
}

fn member_names(central: &str, local: &str) -> TestResult<Vec<u8>> {
    let mut bytes = TestContainer::new()
        .entry(TestEntry::deflated(central, CONTENT))
        .build();
    change(&mut bytes, VERSION, LOCAL_VERSION_10)?;
    bytes
        .get_mut(NAME..NAME + central.len())
        .ok_or("local member name")?
        .copy_from_slice(local.as_bytes());
    Ok(bytes)
}

#[test]
fn matching_components_can_use_local_archive_separators() -> TestResult {
    let data = member_names("shop/metadata/entry.xml", r"shop\metadata\entry.xml")?;
    for encrypted in [false, true] {
        let (_dir, archive) = child(data.clone(), encrypted)?;
        let member = first(&archive)?;
        assert_eq!(member.metadata().zip_local_flags_offset(), Some(FLAGS));
        assert_eq!(member.path(), r"shop\metadata\entry.xml");
        assert_eq!(read_verified(&archive, member)?, CONTENT);
        let expected = if encrypted {
            SourceEncryption::Encrypted
        } else {
            SourceEncryption::Unencrypted
        };
        assert_eq!(
            archive
                .entry_origin(member)
                .ok_or("member origin")?
                .encryption(),
            expected
        );
    }
    Ok(())
}

#[test]
fn separators_cannot_hide_other_disagreements_or_ambiguous_components() -> TestResult {
    for (central, local) in [
        ("shop/a/b", r"Shop\a\b"),
        ("shop/a/b", r"shop\a/c"),
        ("shop/a/b", r"shop\a/b"),
        (r"shop\a/b", r"shop\a\b"),
        (r"shop\a\b", "shop/a/b"),
        ("shop/../b", r"shop\..\b"),
        ("shop/./b", r"shop\.\b"),
        ("shop//b", r"shop\\b"),
        ("/shop/b", r"\shop\b"),
        ("C:/shop/b", r"C:\shop\b"),
    ] {
        assert_unknown(member_names(central, local)?)?;
    }
    Ok(())
}

fn assert_unknown(bytes: Vec<u8>) -> TestResult {
    let (_dir, archive) = child(bytes, false)?;
    let entry = first(&archive)?;
    assert_eq!(
        entry.metadata().zip_local_flags_offset(),
        None,
        "an unsupported or mismatched flag pair provides no proof"
    );
    assert_eq!(
        archive
            .entry_origin(entry)
            .ok_or("member origin")?
            .encryption(),
        SourceEncryption::Unknown,
        "a clear parent cannot settle an unproven member"
    );
    Ok(())
}

#[test]
fn split_or_inconsistent_end_records_cannot_prove_a_clear_member() -> TestResult {
    const END_LEN: usize = 22;
    const DISK: usize = 4;
    const DIRECTORY_DISK: usize = 6;
    const ENTRIES_ON_DISK: usize = 8;
    let fixture = TestContainer::new().entry(TestEntry::stored("member", CONTENT));
    for (field, value) in [(DISK, 1), (DIRECTORY_DISK, 1), (ENTRIES_ON_DISK, 0)] {
        let mut bytes = fixture.build();
        let start = bytes.len().checked_sub(END_LEN).ok_or("end record")?;
        change(&mut bytes, start + field, value)?;
        assert_unknown(bytes)?;
    }
    Ok(())
}

#[test]
fn unmatched_or_unsupported_flags_do_not_establish_a_clear_member() -> TestResult {
    let fixture = TestContainer::new().entry(TestEntry::stored("member", CONTENT));
    for flags in [ENCRYPTED, STRONG, MASKED, DESCRIPTOR, UTF8] {
        assert_unknown(fixture.clone().with_local_flags(flags).build())?;
        let mut bytes = fixture.build();
        set_zip_flags(&mut bytes, flags)?;
        assert_unknown(bytes)?;
    }
    Ok(())
}

#[test]
fn local_disagreements_do_not_upgrade_a_readable_member() -> TestResult {
    let fixture = TestContainer::new().entry(TestEntry::stored("member", CONTENT));
    for at in [VERSION, METHOD, CRC, COMPRESSED, UNCOMPRESSED, NAME] {
        let mut bytes = fixture.build();
        let byte = *bytes.get(at).ok_or("local header field")?;
        change(&mut bytes, at, byte ^ 1)?;
        assert_unknown(bytes)?;
    }
    Ok(())
}
