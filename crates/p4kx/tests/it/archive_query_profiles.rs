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
        let mut expected = query(&path, command, args, &["--provenance", "full"])?;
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
            retain_markers(&mut expected)?;
        }
        let defaults = query(&path, command, args, &[])?;
        assert_eq!(defaults, expected, "default {command:?} {args:?}");
        let explicit = query(&path, command, args, &["--provenance", "markers-only"])?;
        assert_eq!(
            explicit, defaults,
            "explicit markers for {command:?} {args:?}"
        );
    }
    Ok(())
}

fn query(path: &Path, command: &[&str], args: &[&str], profile: &[&str]) -> TestResult<Value> {
    let output = p4kx_testkit::p4kx()?
        .args(["--json", "--key", &test_key().to_hex()])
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
