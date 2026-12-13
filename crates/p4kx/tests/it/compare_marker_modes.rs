// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_testkit::TestValue;

use super::{
    ArchiveBuilder, DataForgeBuilder, NEW, OLD, TestEntry, TestRecord, TestResult, TestStruct,
    TestType, Value, json, p4kx, stdout, write,
};

const TEXT: &str = "Data\\text.txt";

#[test]
fn report_file_and_stdout_use_the_selected_valid_profile() -> TestResult {
    let dir = pair()?;
    for mode in [None, Some("full")] {
        let written = run(dir.path(), &["--report", "comparison.json"], mode)?;
        let saved: Value =
            serde_json::from_slice(&std::fs::read(dir.path().join("comparison.json"))?)?;
        assert_eq!(written, saved, "stdout and file use the same profile");
        assert_valid(&p4kx_comparison::report_schema(), &written)?;
    }
    let markers = run(dir.path(), &[], None)?;
    let full = run(dir.path(), &[], Some("full"))?;
    assert_projection(&markers, &full, &["/entries", "/records"])?;
    let record_origins = "/records/fieldOrigins/~1records~1changes~10~1new~1name";
    assert_eq!(
        markers.pointer(record_origins),
        Some(&json!({"containsEncryptedSource": true})),
        "new Record name retains the encrypted game input"
    );
    Ok(())
}

#[test]
fn schema_drift_and_line_diff_keep_the_same_markers_as_full() -> TestResult {
    let dir = pair()?;
    for (args, label) in [
        (&["--schema"][..], "schema"),
        (&["--diff", TEXT], "line diff"),
    ] {
        let markers = run(dir.path(), args, None)?;
        let full = run(dir.path(), args, Some("full"))?;
        assert_projection(&markers, &full, &[""])?;
        if label == "schema" {
            let schema = p4kx_comparison::schema_report_schema();
            for report in [&markers, &full] {
                assert_valid(&schema, report)?;
            }
        }
        let origins = markers["fieldOrigins"]
            .as_object()
            .ok_or("addressed fields")?;
        assert!(
            origins
                .values()
                .any(|field| field == &json!({"containsEncryptedSource": true})),
            "{label} identifies at least one encrypted contributor"
        );
    }
    Ok(())
}

fn assert_valid(schema: &Value, report: &Value) -> TestResult {
    jsonschema::validator_for(schema)?
        .validate(report)
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn assert_projection(markers: &Value, full: &Value, roots: &[&str]) -> TestResult {
    let mut expected = full.clone();
    for root in roots {
        let section = expected
            .pointer_mut(root)
            .and_then(Value::as_object_mut)
            .ok_or("report section")?;
        let inventory = section.remove("provenance").ok_or("Full inventory")?;
        assert!(
            inventory.pointer("/uses/0").is_some(),
            "{root} retains physical uses"
        );
        let fields = section
            .get_mut("fieldOrigins")
            .and_then(Value::as_object_mut)
            .ok_or("field origins")?;
        for (path, field) in fields {
            let marker = field
                .get("containsEncryptedSource")
                .ok_or_else(|| format!("marker at {path}"))?;
            *field = json!({"containsEncryptedSource": marker});
        }
    }
    assert_eq!(
        markers, &expected,
        "markers preserve the Full comparison values"
    );
    Ok(())
}

fn run(dir: &Path, args: &[&str], mode: Option<&str>) -> Result<Value, Box<dyn std::error::Error>> {
    let mut command = p4kx(dir)?;
    command.args([OLD, NEW, "--json"]).args(args);
    if let Some(mode) = mode {
        command.args(["--provenance", mode]);
    }
    Ok(serde_json::from_str(&stdout(&mut command, 1)?)?)
}

fn pair() -> Result<tempfile::TempDir, Box<dyn std::error::Error>> {
    let directory = tempfile::tempdir()?;
    for (path, name, changed) in [(OLD, "Before", false), (NEW, "After", true)] {
        let mut structure = TestStruct::new("Ship").field("speed", TestType::Int32);
        if changed {
            structure = structure.field("enabled", TestType::Bool);
        }
        let bytes = DataForgeBuilder::new()
            .structure(structure)
            .record(
                TestRecord::new(1, "Ship", name, "ship.xml").value("speed", TestValue::Int32(2)),
            )
            .build();
        let dataforge = TestEntry::stored("Data\\Game2.dcb", bytes);
        let text = TestEntry::stored(TEXT, name.as_bytes().to_vec());
        let archive = if changed {
            ArchiveBuilder::new()
                .entry(dataforge.encrypted())
                .entry(text.encrypted())
        } else {
            ArchiveBuilder::new().entry(dataforge).entry(text)
        };
        write(directory.path(), path, &archive)?;
    }
    Ok(directory)
}
