// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;
use std::process::Output;

use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, GlobalIniBuilder, TestEntry, TestInstance, TestRecord,
    TestStruct, TestType, TestValue,
};
use serde_json::{Value, json};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn run(path: &Path, command: &str, args: &[&str]) -> Result<Value> {
    let output = p4kx_testkit::p4kx()?
        .args(["--provenance", "values-only", "--json", "catalog", command])
        .arg(path)
        .args(args)
        .output()?;
    assert!(output.status.success(), "{command}: {output:?}");
    let text = std::str::from_utf8(&output.stdout)?;
    assert_eq!(text.lines().count(), 1, "{command} compact output");
    for key in [
        "containsEncryptedSource",
        "sourceUsesRefs",
        "incompleteFields",
    ] {
        assert!(!text.contains(key), "{command} returned {key}");
    }
    let report: Value = serde_json::from_str(text)?;
    assert_eq!(report.get("version"), Some(&json!(2)), "{command} version");
    assert_eq!(
        report.get("evidence").and_then(Value::as_str),
        Some("unassessed"),
        "{command} evidence"
    );
    Ok(report)
}

#[test]
fn facility_values_preserve_ship_selection_and_repeated_occurrences() -> Result {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    let database = p4kx_testkit::cargo_grid_facility_database().build();
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database))
        .write_to(&path)?;
    let report = run(&path, "ship-facilities", &["--record-index", "0"])?;
    assert_eq!(report["coverage"]["scope"], "ship");
    assert_eq!(report["coverage"]["rootState"], "present");
    assert_eq!(report["coverage"]["shipRecordIndex"], 0);
    assert_eq!(report["coverage"]["evidence"], "unassessed");
    assert!(report.get("complete").is_none());
    assert!(report.get("configurationDependencies").is_none());
    assert!(report["configurationReadFailures"].is_array());
    assert!(report["coverage"]["roomReadFailures"].is_array());
    let rows = report["rows"].as_array().ok_or("placements")?;
    assert_eq!(rows.len(), 2);
    for (port, row) in rows.iter().enumerate() {
        let position = &row["source"]["position"];
        assert_eq!(position["value"]["portOrdinals"], json!([port]));
        assert_eq!(position["evidence"], "unassessed");
    }
    let missing = run(&path, "ship-facilities", &["--record-index", "88"])?;
    assert_eq!(missing["coverage"]["shipRecordIndex"], 88);
    assert_eq!(missing["coverage"]["rootState"], "absent");
    assert_eq!(missing["rows"], json!([]));
    Ok(())
}

fn boards() -> DataForgeBuilder {
    const COMPONENT: &str = "DataForgeComponentParams";
    const PROVIDER: &str = "EntityComponentMissionBoardUIProvider";
    const BOARD: &str = "MissionBoardType_Base";
    const NOTICE: &str = "MissionBoardType_Notice";
    const ENTITY: &str = "EntityClassDefinition";
    let provider = TestInstance::new(PROVIDER)
        .value("boardType", TestValue::Struct(TestInstance::new(NOTICE)))
        .value("visibleContracts", TestValue::Int32(12));
    let owner = TestRecord::new(
        7,
        ENTITY,
        "EntityClassDefinition.Provider",
        "libs/foundry/records/fixture/board.xml",
    )
    .value(
        "Components",
        TestValue::Array(vec![TestValue::Struct(provider)]),
    );
    DataForgeBuilder::new()
        .version(8)
        .structure(
            TestStruct::new(ENTITY).array("Components", TestType::StrongPointer(COMPONENT.into())),
        )
        .structure(TestStruct::new(COMPONENT))
        .structure(
            TestStruct::new(PROVIDER)
                .parent(COMPONENT)
                .field("boardType", TestType::StrongPointer(BOARD.into()))
                .field("visibleContracts", TestType::Int32),
        )
        .structure(TestStruct::new(BOARD))
        .structure(TestStruct::new(NOTICE).parent(BOARD))
        .record(owner)
}

fn with_notice(database: DataForgeBuilder) -> DataForgeBuilder {
    const GENERATOR: &str = "ContractGenerator";
    const AVAILABILITY: &str = "ContractAvailability";
    const BOARD: &str = "MissionBoardAvailability";
    let contract = TestInstance::new("Contract")
        .value("id", TestValue::Guid(9))
        .value("debugName", TestValue::text("TestDelivery"));
    let availability = TestInstance::new(AVAILABILITY)
        .value("missionBoardAvailability", TestValue::text("Notice"));
    let handler = TestInstance::new("Handler")
        .value("defaultAvailability", TestValue::Struct(availability))
        .value(
            "contracts",
            TestValue::Array(vec![TestValue::Struct(contract)]),
        );
    let owner = TestRecord::new(
        8,
        GENERATOR,
        "ContractGenerator.Delivery",
        "libs/foundry/records/contracts/contractgenerator/delivery.xml",
    )
    .value(
        "generators",
        TestValue::Array(vec![TestValue::Null, TestValue::Struct(handler)]),
    );
    database
        .enumeration(BOARD, ["Notice"])
        .structure(
            TestStruct::new(AVAILABILITY)
                .field("missionBoardAvailability", TestType::Enum(BOARD.into())),
        )
        .structure(
            TestStruct::new("Contract")
                .field("id", TestType::Guid)
                .field("debugName", TestType::String),
        )
        .structure(
            TestStruct::new("Handler")
                .field("defaultAvailability", TestType::Class(AVAILABILITY.into()))
                .array("contracts", TestType::StrongPointer("Contract".into())),
        )
        .structure(
            TestStruct::new(GENERATOR)
                .array("generators", TestType::StrongPointer("Handler".into())),
        )
        .record(owner)
}

#[test]
fn board_values_keep_static_limits_and_independent_summary_selection() -> Result {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(
            "Data/Game2.dcb",
            with_notice(boards()).build(),
        ))
        .write_to(&path)?;
    let report = run(
        &path,
        "board-candidates",
        &[
            "--guid",
            "00000000-0000-0000-0000-000000000007",
            "--language",
            "de",
            "--lang",
            "en",
        ],
    )?;
    assert_eq!(report["requestedLanguages"], json!(["en", "de"]));
    assert_eq!(report["boards"][0]["selection"]["kind"], "notice");
    let limit = &report["boards"][0]["board"]["visibleContracts"];
    assert_eq!(limit["value"], 12);
    assert_eq!(limit["evidence"], "unassessed");
    assert_eq!(report["notice"], json!([0]));
    let summary = &report["summaries"][0];
    assert_eq!(summary["sourceRecordIndex"], 1);
    assert_eq!(summary["handlerIndex"], 1, "null handler keeps its slot");
    assert_eq!(summary["missionBoardAvailability"], "Notice");
    assert_eq!(
        summary["guid"]["value"],
        "00000000-0000-0000-0000-000000000009"
    );
    assert_eq!(summary["guid"]["evidence"], "unassessed");
    assert_eq!(summary["debugName"], "TestDelivery");
    assert_eq!(summary["fieldOrigins"], json!({}));
    assert_eq!(report["selection"]["boardAvailability"], "available");
    assert_eq!(report["selection"]["contractAvailability"], "available");
    assert_eq!(report["selection"]["boards"]["unreadableBodies"], json!([]));
    assert_eq!(report["selection"]["projectionFailures"], json!([]));
    assert!(report.get("coverage").is_none());
    let missing = run(&path, "board-candidates", &["--record-index", "99"])?;
    assert_eq!(missing["boards"], json!([]));
    assert_eq!(
        missing["summaries"], report["summaries"],
        "only board providers are filtered"
    );
    assert_eq!(missing["notice"], report["notice"]);
    assert_eq!(missing["selection"]["boardAvailability"], "available");
    Ok(())
}

fn presets() -> DataForgeBuilder {
    const LAYER: &str = "SEAGlobalSpecialLoadout";
    const PRESET: &str = "SEALoadoutSet";
    const TEAM: &str = "SEALoadoutCollection";
    const ITEM: &str = "SEALoadoutItem";
    let preset = TestInstance::new(PRESET)
        .value("displayName", TestValue::text("@pilot"))
        .value("icon", TestValue::text("ui/pilot.tif"));
    let layer = TestRecord::new(2, LAYER, "FixtureLayer", "fixtures/layer.xml").value(
        "sharedLoadouts",
        TestValue::Array(vec![TestValue::Struct(preset)]),
    );
    DataForgeBuilder::new()
        .version(8)
        .structure(
            TestStruct::new(LAYER)
                .array("sharedLoadouts", TestType::Class(PRESET.into()))
                .array("teamLoadouts", TestType::Class(TEAM.into())),
        )
        .structure(TestStruct::new(TEAM))
        .structure(TestStruct::new(ITEM))
        .structure(
            TestStruct::new(PRESET)
                .field("displayName", TestType::Locale)
                .field("icon", TestType::String)
                .array("itemSlots", TestType::Class(ITEM.into())),
        )
        .record(layer)
        .record(
            TestRecord::new(3, LAYER, "BrokenLayer", "fixtures/broken.xml")
                .with_instance_index(u16::MAX),
        )
}

#[test]
fn preset_values_keep_localized_text_and_physical_layer() -> Result {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    let english = GlobalIniBuilder::new().text("pilot", "Pilot").build();
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", presets().build()))
        .entry(TestEntry::stored(
            "Data/Localization/english/global.ini",
            english,
        ))
        .write_to(&path)?;
    let report = run(
        &path,
        "spawn-loadout-presets",
        &["--record-index", "0", "--language", "de", "--lang", "en"],
    )?;
    assert_eq!(report["requestedLanguages"], json!(["en", "de"]));
    assert_eq!(report["availableLanguages"], json!(["en"]));
    assert_eq!(report["rows"][0]["kind"], "layer");
    let index = &report["rows"][0]["source"]["recordIndex"];
    assert_eq!(index["value"], 0);
    assert_eq!(index["evidence"], "unassessed");
    let label = &report["gameTexts"][0];
    assert_eq!(label["key"]["value"], "@pilot");
    assert_eq!(
        label["translations"]["value"]["en"]["displayText"]["value"],
        "Pilot"
    );
    assert_eq!(report["selection"]["unreadableBodies"], json!([]));
    assert!(report.get("coverage").is_none());
    assert!(report.get("dependencyCoverage").is_none());
    let failed = run(&path, "spawn-loadout-presets", &["--record-index", "1"])?;
    assert_eq!(failed["rows"], json!([]));
    assert_eq!(failed["gameTexts"], json!([]));
    assert_eq!(failed["selection"]["unreadableBodies"], json!([1]));
    Ok(())
}

#[test]
fn catalog_query_help_identifies_supported_provenance_modes() -> Result {
    for command in [
        "part-index",
        "item-storage",
        "ship-facilities",
        "board-candidates",
        "spawn-loadout-presets",
    ] {
        let output = p4kx_testkit::p4kx()?
            .args(["catalog", command, "--help"])
            .output()?;
        assert!(output.status.success(), "{command} help");
        let help = std::str::from_utf8(&output.stdout)?
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            help.contains("--provenance markers-only (default)"),
            "{command} default"
        );
        assert!(
            help.contains("--provenance values-only (unassessed)"),
            "{command} opt-in"
        );
        assert!(
            help.contains("Full provenance is unavailable"),
            "{command} restriction"
        );
    }
    Ok(())
}

#[test]
fn catalog_queries_reject_bad_inputs_without_emitting_a_report() -> Result {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", b"broken".to_vec()))
        .write_to(&path)?;
    for command in [
        "item-storage",
        "ship-facilities",
        "board-candidates",
        "spawn-loadout-presets",
    ] {
        let run = |mode: &str, index: &str| -> Result<Output> {
            Ok(p4kx_testkit::p4kx()?
                .args(["catalog", command])
                .arg(&path)
                .args(["--record-index", index, "--provenance", mode])
                .output()?)
        };
        let checked = run("markers-only", "0")?;
        assert_eq!(
            checked.status.code(),
            Some(5),
            "bad DataForge for {command}"
        );
        assert!(
            checked.stdout.is_empty(),
            "{command} printed checked output"
        );
        assert_eq!(run("values-only", "0")?, checked, "{command} read error");
        for (mode, index) in [("full", "0"), ("values-only", "4294967296")] {
            let refused = run(mode, index)?;
            assert_eq!(refused.status.code(), Some(2), "{command} {mode} {index}");
            assert!(refused.stdout.is_empty(), "invalid arguments for {command}");
        }
    }
    let schema = p4kx_testkit::p4kx()?
        .args(["catalog", "schema", "--provenance", "values-only"])
        .output()?;
    assert_eq!(
        schema.status.code(),
        Some(2),
        "schema requires checked input"
    );
    assert!(schema.stdout.is_empty(), "refused schema emitted output");
    assert!(
        std::str::from_utf8(&schema.stderr)?.contains("requires evidence"),
        "schema refusal explains the evidence requirement"
    );
    Ok(())
}
