// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::path::PathBuf;

use p4kx_export::catalog_queries::equipment::ItemDefinitionSelection;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{Archive, Language};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, GlobalIniBuilder, TestEntity, TestEntry, TestInstance,
    TestRecord, TestStruct, TestType, TestValue,
};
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

fn complete_part() -> DataForgeBuilder {
    const COMPONENT: &str = "DataForgeComponentParams";
    const OWNER: &str = "EntityClassDefinition";
    const ATTACHMENT: &str = "SAttachableComponentParams";
    const DEFINITION: &str = "SItemDefinition";
    const LOCALE: &str = "SCItemLocalization";
    let name = TestInstance::new(LOCALE).value("Name", TestValue::text("@part_name"));
    let definition = TestInstance::new(DEFINITION)
        .value("Type", TestValue::text("PowerPlant"))
        .value("SubType", TestValue::text("Standard"))
        .value("Size", TestValue::UInt16(3))
        .value("Grade", TestValue::Int32(2))
        .value("Tags", TestValue::text("ship"))
        .value("RequiredTags", TestValue::text("power"))
        .value("Localization", TestValue::Struct(name));
    let attachment =
        TestInstance::new(ATTACHMENT).value("AttachDef", TestValue::Struct(definition));
    let record = TestRecord::new(
        7,
        OWNER,
        "EntityClassDefinition.Part",
        "libs/foundry/records/entities/scitem/ships/powerplant/part.xml",
    )
    .value(
        "Components",
        TestValue::Array(vec![TestValue::Struct(attachment)]),
    );
    DataForgeBuilder::new()
        .version(8)
        .structure(
            TestStruct::new(OWNER).array("Components", TestType::StrongPointer(COMPONENT.into())),
        )
        .structure(TestStruct::new(COMPONENT))
        .structure(
            TestStruct::new(ATTACHMENT)
                .parent(COMPONENT)
                .field("AttachDef", TestType::Class(DEFINITION.into())),
        )
        .structure(
            TestStruct::new(DEFINITION)
                .field("Type", TestType::String)
                .field("SubType", TestType::String)
                .field("Size", TestType::UInt16)
                .field("Grade", TestType::Int32)
                .field("Tags", TestType::String)
                .field("RequiredTags", TestType::String)
                .field("Localization", TestType::Class(LOCALE.into())),
        )
        .structure(TestStruct::new(LOCALE).field("Name", TestType::Locale))
        .record(record)
}

#[test]
fn explicit_languages_complete_a_localized_part_but_defaults_include_missing_sources() -> TestResult
{
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    let mut builder =
        ArchiveBuilder::new().entry(TestEntry::stored("Data/Game2.dcb", complete_part().build()));
    for (language, name) in [(Language::English, "Power"), (Language::German, "Strom")] {
        let bytes = GlobalIniBuilder::new().text("part_name", name).build();
        builder = builder.entry(TestEntry::stored(language.global_ini_path(), bytes));
    }
    builder.write_to(&path)?;
    let run = |languages: &[&str]| -> TestResult<(Option<i32>, Value)> {
        let output = p4kx_testkit::p4kx()?
            .args(["catalog", "part-index"])
            .arg(&path)
            .args(languages)
            .output()?;
        Ok((
            output.status.code(),
            serde_json::from_slice(&output.stdout)?,
        ))
    };
    let (status, data) = run(&["--language", "en", "--language", "de"])?;
    assert_eq!(status, Some(0), "both translations are present");
    assert_eq!(data["summary"]["complete"], true, "all requested fields");
    check_localized_row(&data["rows"][0])?;
    assert_eq!(data["summary"]["version"], 1);
    assert!(data["summary"].get("evidence").is_none());
    let (status, values) = run(&[
        "--language",
        "en",
        "--language",
        "de",
        "--provenance",
        "values-only",
    ])?;
    assert_eq!(status, Some(0));
    let mut row = data["rows"][0].clone();
    row["evidence"] = json!("unassessed");
    row["name"] = json!({
        "id": row["name"]["id"]["value"],
        "key": "@part_name",
        "translations": {
            "en": {"sourceText": "Power", "displayText": "Power"},
            "de": {"sourceText": "Strom", "displayText": "Strom"}
        }
    });
    assert_eq!(values["rows"], json!([row]));
    assert_eq!(values["summary"]["requestedLanguages"], json!(["en", "de"]));
    assert_eq!(values["summary"]["items"]["ownerCount"], 1);
    assert_eq!(values["summary"]["version"], 2);
    assert_eq!(values["summary"]["evidence"], "unassessed");
    assert!(values["summary"].get("complete").is_none());
    assert!(values["summary"]["items"].get("coverage").is_none());
    let (status, default) = run(&[])?;
    assert_eq!(status, Some(1), "absent supported languages");
    check_missing_languages(&default);
    Ok(())
}

fn check_localized_row(row: &Value) -> TestResult {
    assert_eq!(
        row["guid"], "00000000-0000-0000-0000-000000000007",
        "canonical identity"
    );
    assert_eq!(row["className"], "Part", "physical identity");
    assert_eq!(row["requiredTags"], "power", "fit conditions");
    let name = &row["name"];
    assert_eq!(name["key"], marker("@part_name"), "public key");
    let translations = &name["translations"];
    assert_eq!(
        translations["containsEncryptedSource"], false,
        "clear language sources"
    );
    for (code, text) in [("en", "Power"), ("de", "Strom")] {
        let forms = translations
            .get("value")
            .and_then(|values| values.get(code))
            .ok_or("missing requested translation")?;
        assert_eq!(forms["sourceText"], marker(text), "source {code}");
        assert_eq!(forms["displayText"], marker(text), "display {code}");
    }
    Ok(())
}

fn check_missing_languages(default: &Value) {
    let summary = &default["summary"];
    assert_eq!(
        summary["requestedLanguages"],
        json!(Language::ALL.map(Language::code)),
        "all supported languages"
    );
    assert_eq!(summary["complete"], false, "missing translations");
    assert_eq!(
        summary.pointer("/items/coverage/incompleteFields"),
        Some(&json!([0])),
        "physical coverage"
    );
}

fn marker(value: &str) -> Value {
    json!({"state": "present", "value": value, "containsEncryptedSource": false})
}

#[test]
fn values_preserve_physical_aliases_and_report_missing_indices() -> TestResult {
    let (_dir, path) = fixture()?;
    let run = |selection: &[&str]| -> TestResult<(Option<i32>, Value)> {
        let output = p4kx_testkit::p4kx()?
            .args([
                "--provenance",
                "values-only",
                "--json",
                "catalog",
                "part-index",
            ])
            .arg(&path)
            .args(selection)
            .output()?;
        let text = std::str::from_utf8(&output.stdout)?;
        assert_eq!(text.lines().count(), 1);
        let report: Value = serde_json::from_str(text)?;
        let rows = report["rows"].as_array().ok_or("part rows")?;
        assert_eq!(
            text.matches(r#""evidence":"unassessed""#).count(),
            rows.len() + 1,
            "one marker per row and one on the summary"
        );
        Ok((output.status.code(), report))
    };
    let (status, values) = run(&[])?;
    assert_eq!(status, Some(0));
    let rows = values["rows"].as_array().ok_or("part rows")?;
    assert_eq!(rows.len(), 2);
    for (index, row) in rows.iter().enumerate() {
        assert_eq!(row["recordIndex"], index);
        assert_eq!(row["guid"], "00000000-0000-0000-0000-000000000007");
        assert_eq!(row["evidence"], "unassessed");
        assert_eq!(row["name"], Value::Null);
    }
    let (status, missing) = run(&["--record-index", "88"])?;
    assert_eq!(status, Some(1));
    assert_eq!(
        missing["summary"]["items"]["missingRecordIndices"],
        json!([88])
    );
    assert_eq!(missing["summary"]["evidence"], "unassessed");
    let (status, empty) = run(&["--guid", "00000000-0000-0000-0000-000000000000"])?;
    assert_eq!(status, Some(0));
    assert_eq!(empty["rows"], json!([]));
    Ok(())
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
            expected.push(json!({
                "recordIndex": index, "guid": row.guid.to_string(), "className": row.class_name,
                "name": row.name, "itemType": row.item_type, "itemSubtype": row.item_subtype,
                "size": row.size, "grade": row.grade, "tags": row.tags, "requiredTags": row.required_tags
            }));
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
        std::str::from_utf8(&help.stdout)?
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .contains("all supported languages"),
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
        if flags == ["--provenance", "full"] {
            let error = std::str::from_utf8(&output.stderr)?;
            assert!(
                error.contains("does not support full provenance"),
                "{error}"
            );
            assert!(error.contains("markers-only"), "{error}");
        }
    }
    Ok(())
}
