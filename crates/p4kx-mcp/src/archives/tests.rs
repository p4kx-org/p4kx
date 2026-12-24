// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use p4kx_extraction::EvidenceMode;
use p4kx_testkit::{ArchiveBuilder, TestEntry, other_test_key, test_key};

use super::Archives;
use crate::error::ToolError;
use crate::page::Page;

fn archive(dir: &Path, name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let path = dir.join(name);
    ArchiveBuilder::new()
        .entry(TestEntry::stored("a.txt", name.as_bytes().to_vec()))
        .write_to(&path)?;
    Ok(path)
}

#[test]
fn manifest_hotfix_invalidates_cached_archives_and_cursors() -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let path = archive(dir.path(), "a.p4k")?;
    let archives = Archives::default();
    let write = |id| p4kx_testkit::write_build_manifest(dir.path(), "test", "1.0", "42", id);
    write("00000001-a000")?;
    let first = archives.get(&path)?;
    let cursor = Page::new(&first.version(), None, Some(1))?.next_cursor(2)?;
    let cursor = cursor.as_deref().ok_or("next page")?;
    assert!(
        Page::new(&archives.forge(&path)?.version(), Some(cursor), None).is_ok(),
        "an archive-backed DataForge uses the archive cursor identity"
    );
    write("00000001-b000")?;
    let second = archives.get(&path)?;
    assert!(
        !Arc::ptr_eq(&first, &second),
        "the full ID distinguishes hotfixes"
    );
    assert!(
        matches!(
            Page::new(&archives.forge(&path)?.version(), Some(cursor), None),
            Err(ToolError::BadCursor(_))
        ),
        "the old listing cannot continue across a manifest change"
    );
    archives.get(&archive(dir.path(), "b.p4k")?)?;
    archives.get(&archive(dir.path(), "c.p4k")?)?;
    write("00000001-c000")?;
    let third = archives.get(&path)?;
    assert!(
        !Arc::ptr_eq(&first, &third) && !Arc::ptr_eq(&second, &third),
        "evicted archives with live handles must also match the manifest"
    );
    assert!(
        Arc::ptr_eq(&third, &archives.get(&path)?),
        "unchanged archive is reused"
    );
    Ok(())
}

#[test]
fn an_evicted_archive_that_is_still_in_use_is_reused() -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let (a, b, c) = (
        archive(dir.path(), "a.p4k")?,
        archive(dir.path(), "b.p4k")?,
        archive(dir.path(), "c.p4k")?,
    );
    let archives = Archives::default();
    let in_use = archives.get(&a)?;
    archives.get(&b)?;
    archives.get(&c)?;

    let again = archives.get(&a)?;
    let spelled = archives.get(&dir.path().join(".").join("a.p4k"))?;

    assert!(Arc::ptr_eq(&in_use, &again), "not opened a second time");
    assert!(Arc::ptr_eq(&in_use, &spelled), "whatever the spelling");
    Ok(())
}

#[test]
fn an_evicted_archive_nobody_holds_is_opened_again() -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let (a, b, c) = (
        archive(dir.path(), "a.p4k")?,
        archive(dir.path(), "b.p4k")?,
        archive(dir.path(), "c.p4k")?,
    );
    let archives = Archives::default();
    let first = Arc::downgrade(&archives.get(&a)?);
    archives.get(&b)?;
    archives.get(&c)?;

    assert!(first.upgrade().is_none(), "dropped with nobody holding it");
    assert_eq!(
        archives.get(&a)?.archive().entries().len(),
        1,
        "opened anew"
    );
    Ok(())
}

#[test]
fn the_kept_audio_index_built_with_the_key_is_reused() -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let path = archive(dir.path(), "a.p4k")?;
    let opened = Archives::default().get(&path)?;
    opened.archive().set_key(test_key());

    let values = opened.audio_index(EvidenceMode::ValuesOnly);
    assert_eq!(
        values.evidence_mode(),
        EvidenceMode::ValuesOnly,
        "plain initial index"
    );
    let first = opened.audio_index(EvidenceMode::Checked);
    assert!(
        !Arc::ptr_eq(&first, &values),
        "checked requests cannot reuse unassessed data"
    );
    assert_eq!(
        first.evidence_mode(),
        EvidenceMode::Checked,
        "upgraded index"
    );
    let reused = opened.audio_index(EvidenceMode::ValuesOnly);
    assert!(
        Arc::ptr_eq(&first, &reused),
        "a warm index supplies the same values"
    );
    opened.archive().set_key(other_test_key());
    let second = opened.audio_index(EvidenceMode::Checked);

    assert!(
        Arc::ptr_eq(&first, &second),
        "complete, so never read again"
    );
    Ok(())
}
