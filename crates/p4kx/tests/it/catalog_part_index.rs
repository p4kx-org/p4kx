// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::path::PathBuf;

use p4kx_export::catalog_queries::equipment::ItemDefinitionSelection;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{Archive, Language};
use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry};
use serde_json::{Value, json};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

fn fixture() -> TestResult<(tempfile::TempDir, PathBuf)> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    let mut database = p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8));
    for name in ["Part_A", "Part_B"] {
        let record = TestEntity::new(
            7,
            name,
            format!("libs/foundry/records/entities/scitem/ships/powerplant/{name}.xml"),
        )
        .attach_type("PowerPlant")
        .size(1)
        .record();
        database = database.record(record);
    }
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .write_to(&path)?;
    Ok((dir, path))
}

#[test]
fn compact_part_rows_and_coverage_match_the_sdk() -> TestResult {
    let (_dir, path) = fixture()?;
    let archive = Archive::open(&path)?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::English, Language::German]),
        None,
    )?;
    let mut expected = Vec::new();
    let summary = session.parsed(None)?.visit_part_index(
        ItemDefinitionSelection::Records(CatalogRecordSelection::All),
        None,
        |index, row| -> TestResult {
            let mut fields = serde_json::to_value(row)?;
            fields["recordIndex"] = json!(index);
            expected.push(fields);
            Ok(())
        },
    )?;
    assert_eq!(expected.len(), 2, "one row per physical alias");
    let output = p4kx_testkit::p4kx()?
        .args(["catalog", "part-index"])
        .arg(&path)
        .args(["--language", "de", "--lang", "en", "--json"])
        .output()?;
    assert_eq!(
        output.status.code(),
        Some(1),
        "missing fit fields and names"
    );
    assert_eq!(
        std::str::from_utf8(&output.stdout)?.lines().count(),
        1,
        "compact JSON"
    );
    let actual: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(actual["rows"], json!(expected), "ordered fields");
    assert_eq!(
        actual["summary"]["items"],
        serde_json::to_value(summary)?,
        "exact coverage"
    );
    assert_eq!(
        actual["summary"]["requestedLanguages"],
        json!(["en", "de"]),
        "canonical order"
    );
    assert_eq!(actual["summary"]["complete"], false, "partial result");
    Ok(())
}

#[test]
fn missing_physical_index_and_unmatched_guid_have_distinct_coverage() -> TestResult {
    let (_dir, path) = fixture()?;
    let missing = p4kx_testkit::p4kx()?
        .args(["catalog", "part-index"])
        .arg(&path)
        .args(["--record-index", "88"])
        .output()?;
    assert_eq!(missing.status.code(), Some(1), "missing record");
    let actual: Value = serde_json::from_slice(&missing.stdout)?;
    assert_eq!(
        actual["summary"]["items"]["missingRecordIndices"],
        json!([88]),
        "missing index"
    );
    let empty = p4kx_testkit::p4kx()?
        .args(["catalog", "part-index"])
        .arg(path)
        .args(["--guid", "00000000-0000-0000-0000-000000000000"])
        .output()?;
    assert!(
        empty.status.success(),
        "unmatched GUID in a readable selection"
    );
    let actual: Value = serde_json::from_slice(&empty.stdout)?;
    assert_eq!(actual["rows"], json!([]), "no admitted owners");
    Ok(())
}

#[test]
fn part_index_help_and_invalid_arguments_are_handled_before_reading_input() -> TestResult {
    let help = p4kx_testkit::p4kx()?
        .args(["catalog", "part-index", "--help"])
        .output()?;
    assert!(help.status.success(), "help");
    assert!(
        std::str::from_utf8(&help.stdout)?.contains("--language"),
        "language selector"
    );
    for flags in [
        &["--provenance", "full"][..],
        &["--out", "unused.json"],
        &[
            "--record-index",
            "0",
            "--guid",
            "00000000-0000-0000-0000-000000000000",
        ],
    ] {
        let output = p4kx_testkit::p4kx()?
            .args(["catalog", "part-index", "absent.p4k"])
            .args(flags)
            .output()?;
        assert_eq!(output.status.code(), Some(2), "{flags:?}");
        assert!(output.stdout.is_empty(), "no partial JSON for {flags:?}");
    }
    Ok(())
}
