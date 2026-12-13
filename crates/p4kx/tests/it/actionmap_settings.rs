// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::path::Path;

use p4kx_testkit::TestEntry;
use serde_json::{Value, json};

use super::{TestResult, archive};

#[test]
fn settings_cli_publishes_json_for_complete_and_partial_profiles() -> TestResult {
    const VALUE: &str = "/settings/documents/1/elements/1/declarations/1/value/value";
    const GENERAL: &str = "Data/Libs/Config/Profiles/default/attributes.xml";
    const VR: &str = "Data/Libs/Config/Profiles/default/attributesVR.xml";
    const VALID: &str = "<Attributes><Attr name='fixture_setting' value='001.50'/></Attributes>";

    let directory = tempfile::tempdir()?;
    for (bytes, code, expected) in [(VALID, 0, "read"), ("not XML", 1, "malformed")] {
        let path = archive(
            directory.path(),
            vec![
                TestEntry::stored(GENERAL, bytes),
                TestEntry::stored(VR, VALID).encrypted(),
            ],
        )?;
        let markers = read(&path, &[], code)?;
        assert_eq!(
            markers,
            read(&path, &["--provenance", "markers-only"], code)?,
            "the default profile uses markers"
        );
        assert_eq!(
            markers
                .pointer("/settings/documents/0/status/value")
                .and_then(Value::as_str),
            Some(expected),
            "the CLI preserves the General decision even on partial failure"
        );
        assert_eq!(
            markers.pointer(VALUE),
            Some(&json!({"state": "present", "value": "001.50", "containsEncryptedSource": true})),
            "the unambiguous VR setting and encryption survive both exits"
        );
        let mut full = read(&path, &["--provenance", "full"], code)?;
        let uses = full
            .pointer("/provenance/uses")
            .and_then(Value::as_array)
            .ok_or("full inventory")?;
        let id = full
            .pointer(VALUE)
            .and_then(|v| v.pointer("/sourceUsesRefs/0"))
            .ok_or("VR use")?;
        assert!(
            uses.iter().any(|entry| entry.get("id") == Some(id)),
            "the encrypted value references this report's inventory"
        );
        full.as_object_mut().ok_or("report")?.remove("provenance");
        retain_settings(&mut full);
        assert_eq!(
            markers, full,
            "both profiles preserve all document values and markers"
        );
    }
    Ok(())
}

fn read(path: &Path, options: &[&str], code: i32) -> Result<Value, Box<dyn Error>> {
    let output = p4kx_testkit::p4kx()?
        .args([
            "--key",
            &p4kx_testkit::test_key().to_hex(),
            "actionmap",
            "settings",
        ])
        .arg(path)
        .args(options)
        .output()?;
    assert_eq!(
        output.status.code(),
        Some(code),
        "profile result: {output:?}"
    );
    Ok(serde_json::from_slice(&output.stdout)?)
}

fn retain_settings(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            if fields.contains_key("containsEncryptedSource") {
                fields.remove("sourceUsesRefs");
                fields.remove("sourceSetComplete");
            }
            fields.values_mut().for_each(retain_settings);
        }
        Value::Array(values) => values.iter_mut().for_each(retain_settings),
        _ => {}
    }
}
