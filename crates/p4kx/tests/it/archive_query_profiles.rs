// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_testkit::{ArchiveBuilder, TestContainer, TestEntry, test_key};
use serde_json::Value;

use crate::query_profiles::retain_markers;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[test]
fn archive_queries_keep_values_and_encryption_markers_by_default() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    let room = TestContainer::new().entry(TestEntry::stored("room.xml", b"<Room/>".to_vec()));
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data\\group.dds", [1; 4]))
        .entry(TestEntry::deflated("Data\\group.dds.1", [2; 4]).encrypted())
        .entry(TestEntry::deflated("Data\\room.socpak", room.build()).encrypted())
        .entry(
            TestEntry::stored(
                "Data\\Localization\\english\\global.ini",
                b"key=match\n".to_vec(),
            )
            .encrypted(),
        )
        .write_to(&path)?;
    let key = test_key().to_hex();
    for (command, args) in [
        (["info"].as_slice(), [].as_slice()),
        (&["list"], &[]),
        (&["list"], &["--parts"]),
        (&["search"], &["group"]),
        (&["socpak", "list"], &["Data\\room.socpak"]),
        (&["grep"], &["match", "--in", "loc"]),
        (&["grep"], &["absent", "--in", "loc"]),
        (&["loc", "languages"], &[]),
        (&["loc", "get"], &["key", "--lang", "en"]),
    ] {
        check_profiles(&path, &["--key", &key], command, args, |expected| {
            if matches!(command, ["list" | "search"] | ["socpak", "list"]) {
                for row in expected
                    .get_mut("entries")
                    .and_then(Value::as_array_mut)
                    .ok_or("entry rows")?
                {
                    retain_markers(row)?;
                }
            }
            if !matches!(command, ["list" | "search"]) {
                retain_markers(expected)?;
            }
            Ok(())
        })?;
    }
    Ok(())
}

/// Compares default and explicit marker output with a projection of the same full query.
pub(crate) fn check_profiles(
    path: &Path,
    global_args: &[&str],
    command: &[&str],
    args: &[&str],
    project: impl FnOnce(&mut Value) -> TestResult,
) -> TestResult {
    let read = |profile: &[&str]| query(path, global_args, command, args, profile);
    let mut expected = read(&["--provenance", "full"])?;
    project(&mut expected)?;
    let defaults = read(&[])?;
    assert_eq!(defaults, expected, "default {command:?} {args:?}");
    let explicit = read(&["--provenance", "markers-only"])?;
    assert_eq!(
        explicit, expected,
        "explicit markers for {command:?} {args:?}"
    );
    Ok(())
}

fn query(
    path: &Path,
    global_args: &[&str],
    command: &[&str],
    args: &[&str],
    profile: &[&str],
) -> TestResult<Value> {
    let output = p4kx_testkit::p4kx()?
        .arg("--json")
        .args(global_args)
        .args(command)
        .arg(path)
        .args(args)
        .args(profile)
        .output()?;
    assert!(
        output.status.success(),
        "query {command:?} succeeded: {output:?}"
    );
    let mut result: Value = serde_json::from_slice(&output.stdout)?;
    if command == ["grep"] {
        result
            .as_object_mut()
            .ok_or("grep object")?
            .remove("elapsed_ms")
            .ok_or("grep duration")?;
    }
    Ok(result)
}
