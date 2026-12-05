// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_screens::StillFormat;
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestCanvas, TestEntry, TestValue, TestWidget, screens_schema,
};
use serde_json::{Value, json};

use super::{CANVAS, TestResult, marker, render};

#[test]
fn screen_runtime_target_keeps_its_exact_encrypted_widget_source() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = dir.path().join("Data.p4k");
    let canvas = TestCanvas::new(0x82b6, "origin_panel", 16.0, 8.0)
        .raw()
        .brand_style(0x82b7, Vec::new())
        .widget(TestWidget::display("root"))
        .widget(
            TestWidget::new("BuildingBlocks_WidgetRuntimeImage", "display")
                .parent("root")
                .with("imageSource", TestValue::text("SyntheticTarget")),
        );
    let forge = screens_schema(DataForgeBuilder::new())
        .record(canvas.record())
        .build();
    ArchiveBuilder::new()
        .entry(TestEntry::zstd("Data/Game2.dcb", forge).encrypted())
        .write_to(&archive)?;
    let output = dir.path().join("screen.png");
    let report = render(&archive, CANVAS, &output, StillFormat::Png)?;
    let location = report.pointer("/content_omissions/0/widget_input/record_index");
    assert_eq!(
        report.pointer("/content_omissions/0/code"),
        Some(&json!("runtime_target")),
        "identify the omitted game render target"
    );
    assert_eq!(
        report.pointer("/content_omissions/0/source"),
        Some(&json!("SyntheticTarget")),
        "keep the literal runtime name"
    );
    assert_source(
        &report,
        "/content_omissions/0/source",
        location,
        "scene[1].imageSource",
    )?;
    check_brand(&report, location)
}

fn check_brand(report: &Value, location: Option<&Value>) -> TestResult {
    let [issue] = report
        .get("brand_style_diagnostics")
        .and_then(Value::as_array)
        .ok_or("brand diagnostics")?
        .as_slice()
    else {
        return Err("expected one unresolved brand".into());
    };
    assert_eq!(
        issue,
        &json!({
            "record_index": location,
            "canvas_guid": "00000000-0000-0000-0000-0000000082b6",
            "slot": 0,
            "field": "brandIdentifier",
            "target_guid": "00000000-0000-0000-0000-0000000082b7",
            "state": "missing",
            "selection": "selected"
        }),
        "the unresolved brand retains its original target and selection"
    );
    assert_source(
        report,
        "/brand_style_diagnostics/0/target_guid",
        location,
        "brandStyles[0].brandIdentifier",
    )
}

fn assert_source(
    report: &Value,
    field: &str,
    location: Option<&Value>,
    original_field: &str,
) -> TestResult {
    assert_eq!(
        marker(report, field),
        Some(true),
        "the source value comes from encrypted DataForge"
    );
    let refs = report
        .get("fieldOrigins")
        .and_then(|rows| rows.get(field))
        .and_then(|origin| origin.get("sourceUsesRefs"))
        .and_then(Value::as_array)
        .ok_or("runtime diagnostic source-use refs")?;
    let original = report
        .pointer("/provenance/uses")
        .and_then(Value::as_array)
        .ok_or("render source-use inventory")?;
    assert!(
        original.iter().any(|used| {
            used.get("id").is_some_and(|id| refs.contains(id))
                && used.pointer("/location/recordIndex") == location
                && used.pointer("/location/field") == Some(&json!(original_field))
        }),
        "the reported value cites the original canvas field"
    );
    Ok(())
}
