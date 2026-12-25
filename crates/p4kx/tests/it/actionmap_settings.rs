// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::path::Path;

use p4kx_extraction::EvidenceMode;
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
    let general = || TestEntry::stored(GENERAL, VALID);
    for (mut entries, code, expected) in [
        (vec![general()], 0, "read"),
        (vec![], 0, "missing"),
        (vec![general(), general()], 1, "ambiguous"),
        (vec![general().with_crc32c(0)], 1, "unreadable"),
        (vec![TestEntry::stored(GENERAL, "not XML")], 1, "malformed"),
    ] {
        entries.push(TestEntry::stored(VR, VALID).encrypted());
        let path = archive(directory.path(), entries)?;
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
        project_settings(&mut full, EvidenceMode::Checked);
        assert_eq!(
            markers, full,
            "both checked profiles preserve all document values and markers"
        );

        check_unassessed_report(&path, markers, code, expected)?;
    }
    Ok(())
}

fn check_unassessed_report(
    path: &Path,
    mut markers: Value,
    code: i32,
    expected: &str,
) -> TestResult {
    let mut values = read(path, &["--provenance", "values-only"], code)?;
    let report = values.as_object_mut().ok_or("values report")?;
    assert_eq!(
        report.remove("evidence"),
        Some(json!("unassessed")),
        "the report identifies the skipped assessment for {expected}"
    );
    assert!(!report.contains_key("coverage"), "no coverage claim");
    project_settings(&mut markers, EvidenceMode::ValuesOnly);
    assert_eq!(
        values, markers,
        "only source assessments change for {expected}"
    );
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

fn project_settings(value: &mut Value, mode: EvidenceMode) {
    match value {
        Value::Object(fields) => {
            if fields.contains_key("containsEncryptedSource") {
                fields.remove("sourceUsesRefs");
                fields.remove("sourceSetComplete");
                if mode == EvidenceMode::ValuesOnly {
                    fields.remove("containsEncryptedSource");
                    fields.insert("evidence".into(), json!("unassessed"));
                }
            }
            for field in fields.values_mut() {
                project_settings(field, mode);
            }
        }
        Value::Array(values) => {
            for item in values {
                project_settings(item, mode);
            }
        }
        _ => {}
    }
}
