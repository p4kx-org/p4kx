// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_screens::CanvasBindings;
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestCanvas, TestEntry, TestOp, entity_schema, p4kx,
    screens_sample, screens_schema, test_key,
};
use serde_json::Value;

use super::{MFD, TestResult};

fn read(
    path: &Path,
    selector: &str,
    options: &[&str],
) -> Result<Value, Box<dyn std::error::Error>> {
    read_action(path, "bindings", selector, options)
}

fn read_action(
    path: &Path,
    action: &str,
    selector: &str,
    options: &[&str],
) -> Result<Value, Box<dyn std::error::Error>> {
    let output = p4kx()?
        .args(["--key", &test_key().to_hex(), "--json", "ui", action])
        .arg(path)
        .arg(selector)
        .args(options)
        .output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(serde_json::from_slice(&output.stdout)?)
}

#[test]
fn canvas_slots_and_styles_match_by_path_guid_and_physical_index() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::zstd("Data/Game2.dcb", screens_sample().build()).encrypted())
        .write_to(&path)?;
    let markers = read(&path, MFD, &[])?;
    let guid = markers["guid"].as_str().ok_or("canvas GUID")?;
    let index = markers["recordIndex"].as_u64().ok_or("canvas index")?;
    assert_eq!(read(&path, guid, &[])?, markers);
    assert!(markers.get("provenance").is_none());
    let data = &markers["declarations"];
    assert!(data["operations"].is_array());
    assert!(data["defaultStyles"]["entries"].is_array());
    assert_eq!(data["scene"][1]["$type"], "BuildingBlocks_WidgetCard");
    assert!(
        markers["fieldOrigins"]
            .as_object()
            .ok_or("origins")?
            .iter()
            .any(|(path, origin)| {
                path.starts_with("/scene/") && origin["containsEncryptedSource"] == true
            })
    );

    let full = read(&path, &index.to_string(), &["--provenance", "full"])?;
    assert_eq!(&full["declarations"], data);
    assert!(full["provenance"]["uses"][0].get("source").is_some());
    check_header(&markers, &full, true)?;
    for (path, origin) in full["fieldOrigins"].as_object().ok_or("origins")? {
        assert!(
            data.pointer(path).is_some(),
            "missing declaration at {path}"
        );
        assert_eq!(
            markers["fieldOrigins"][path]["containsEncryptedSource"],
            origin["containsEncryptedSource"]
        );
    }
    Ok(())
}

#[test]
fn local_links_require_the_canvas_slot_and_concrete_type() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    let canvas = TestCanvas::new(0x5a00_0000_0000_4000_8000_0000_0000_0010, "yield", 10., 10.)
        .operation("amount", TestOp::NamedNumVar("yield"))
        .operation("gate", TestOp::NumIs("amount", "GreaterOrEqual", 0.125));
    let bytes = screens_schema(entity_schema(DataForgeBuilder::new()))
        .record(canvas.record())
        .build();
    ArchiveBuilder::new()
        .entry(TestEntry::zstd("Data/Game2.dcb", bytes))
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, None)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let view = CanvasBindings::read(&entry, &forge, 0)?;
    let ops = view.operations().ok_or("operation slots")?;
    assert_eq!(ops[1]["type"], "GreaterOrEqual");
    assert_eq!(ops[1]["number"], 0.125);
    let source = &ops[1]["input"];
    assert_eq!(view.linked_operation(source), Some(&ops[0]));
    for (key, value) in [
        ("guid", "00000000-0000-4000-8000-000000000001"),
        ("path", "other.xml"),
        ("at", "operations[2]"),
        ("at", "operations[+0]"),
        ("at", "operations[00]"),
        ("type", "Other"),
    ] {
        let mut invalid = source.clone();
        invalid[key] = Value::from(value);
        assert_eq!(view.linked_operation(&invalid), None);
    }
    Ok(())
}

#[test]
fn unknown_canvas_is_an_input_error() -> TestResult {
    let folder = tempfile::tempdir()?;
    p4kx()?
        .args(["--json", "ui", "bindings"])
        .arg(super::archive(folder.path())?)
        .arg("4294967295")
        .assert()
        .code(2)
        .stdout("");
    Ok(())
}

#[test]
fn shared_style_preserves_rules_and_rejects_other_owners() -> TestResult {
    use p4kx_screens::{StyleBindings, style_record_index};
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    let bytes = style_bytes();
    ArchiveBuilder::new()
        .entry(TestEntry::zstd("Data/Game2.dcb", bytes).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(&path, Some(test_key()))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let guid = "5a000000-0000-4000-8000-000000000030";
    let index = style_record_index(&forge, guid)?;
    let view = StyleBindings::read(&entry, &forge, index)?;
    let markers = read_action(&path, "style", guid, &[])?;
    assert_eq!(serde_json::to_value(&view)?, markers);
    assert_eq!(
        read_action(&path, "style", &view.record_path, &[])?,
        markers
    );
    assert!(markers.get("provenance").is_none());
    assert_eq!(
        markers["declarations"]["entries"]
            .as_array()
            .ok_or("style entries")?
            .len(),
        1
    );
    assert_eq!(
        markers["declarations"]["colorStyles"],
        serde_json::json!([])
    );
    assert!(
        markers["fieldOrigins"]
            .as_object()
            .ok_or("origins")?
            .iter()
            .any(|(path, v)| path.starts_with("/entries/") && v["containsEncryptedSource"] == true)
    );
    let full = read_action(
        &path,
        "style",
        &index.to_string(),
        &["--provenance", "full"],
    )?;
    assert_eq!(full["declarations"], markers["declarations"]);
    assert!(full["provenance"]["uses"][0].get("source").is_some());
    check_header(&markers, &full, true)?;
    assert!(CanvasBindings::read(&entry, &forge, index).is_err());
    reject_invalid_style_selectors(&path)
}

fn reject_invalid_style_selectors(path: &Path) -> TestResult {
    for invalid in [
        "5a000000-0000-4000-8000-000000000031",
        "4294967295",
        "absent",
    ] {
        p4kx()?
            .args(["--key", &test_key().to_hex(), "--json", "ui", "style"])
            .arg(path)
            .arg(invalid)
            .assert()
            .code(2)
            .stdout("");
    }
    Ok(())
}

fn style_bytes() -> Vec<u8> {
    use p4kx_testkit::{TestStyle, TestStyleEntry};
    let style = TestStyle::new(
        0x5a00_0000_0000_4000_8000_0000_0000_0030,
        "contrast",
        vec![],
    )
    .entry(TestStyleEntry::new("progress"));
    let canvas = TestCanvas::new(
        0x5a00_0000_0000_4000_8000_0000_0000_0031,
        "screen",
        10.,
        10.,
    );
    screens_schema(entity_schema(DataForgeBuilder::new()))
        .record(style.record())
        .record(canvas.record())
        .build()
}

#[test]
fn plain_canvas_and_style_headers_retain_plain_origins() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::zstd("Data/Game2.dcb", style_bytes()))
        .write_to(&path)?;
    for (action, index) in [("style", "0"), ("bindings", "1")] {
        let markers = read_action(&path, action, index, &[])?;
        let full = read_action(&path, action, index, &["--provenance", "full"])?;
        check_header(&markers, &full, false)?;
    }
    Ok(())
}

fn header_origin<'a>(report: &'a Value, path: &str) -> Option<&'a Value> {
    report.get("headerOrigins")?.get(path)
}

fn check_header(markers: &Value, full: &Value, encrypted: bool) -> TestResult {
    let uses = full
        .pointer("/provenance/uses")
        .and_then(Value::as_array)
        .ok_or("source uses")?;
    let index = full["recordIndex"].as_u64().ok_or("physical index")?;
    for (path, field, role) in [
        ("/recordIndex", "recordIndex", "selector"),
        ("/guid", "guid", "payload"),
        ("/recordPath", "fileName", "conversion"),
    ] {
        assert_eq!(
            markers.pointer(path),
            full.pointer(path),
            "both modes preserve {path}"
        );
        assert_eq!(
            header_origin(markers, path),
            Some(&serde_json::json!({"containsEncryptedSource": encrypted})),
            "the compact header retains only the encryption marker for {path}"
        );
        let receipt = header_origin(full, path).ok_or("full header origin")?;
        assert_eq!(
            receipt["containsEncryptedSource"], encrypted,
            "the full marker follows the input for {path}"
        );
        assert_eq!(
            receipt["sourceSetComplete"], true,
            "the original header proves {path}"
        );
        let [id] = receipt["sourceUsesRefs"]
            .as_array()
            .ok_or("header uses")?
            .as_slice()
        else {
            return Err("expected one header contributor".into());
        };
        let source = uses
            .iter()
            .find(|row| &row["id"] == id)
            .ok_or("header input")?;
        assert_eq!(
            source["role"], role,
            "the original header role matches {path}"
        );
        assert_eq!(
            source["location"],
            serde_json::json!({
                "type": "subresource",
                "namespace": "dataforgeRecordHeader",
                "indices": [index.to_string()],
                "field": field
            }),
            "the original record header supplies {path}"
        );
    }
    Ok(())
}
