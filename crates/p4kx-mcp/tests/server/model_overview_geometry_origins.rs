// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{TestEntry, TestModel};
use serde_json::{Value, json};

use super::{BASE, LOD, MODEL, assert_marker};
use crate::model_item_origin_checks::{assert_all_addresses, field, uses};
use crate::support::{Install, TestResult};

#[test]
fn model_overview_uses_the_admitted_base_geometry_and_no_higher_lod() -> TestResult {
    let model = TestModel::cube().with_lod(TestModel::cube());
    let install = Install::new(vec![
        TestEntry::zstd(MODEL, model.cgf()),
        TestEntry::zstd(BASE, model.cgfm()).encrypted(),
        TestEntry::zstd(
            "Data/overview_lod1.cgf",
            model.lod_cgf(1).ok_or("LOD model")?,
        ),
        TestEntry::zstd(LOD, model.lod_cgfm(1).ok_or("LOD geometry")?).encrypted(),
    ])?;
    let mut server = install.serve(&["--archive", "LIVE"])?;
    let response = server.call("get_model_info", &json!({"path": MODEL}))?;
    assert_all_addresses(&response)?;
    let overview = response.get("structuredContent").ok_or("model overview")?;
    assert_eq!(
        overview.get("geometry"),
        Some(&json!("overview.cgfm")),
        "the base companion still supplies the name",
    );
    let lods = overview["lods"].as_array().ok_or("emitted LODs")?;
    assert_eq!(
        lods.len(),
        2,
        "the admitted higher LOD contributes elsewhere"
    );
    assert_marker(field(overview, "geometry")?, true);
    let actual = geometry_uses(overview)?;
    assert_eq!(actual.len(), 3, "the complete retained subset");
    for expected in [
        (MODEL, "conversion", "path"),
        (BASE, "selector", "path"),
        (BASE, "selector", "signature"),
    ] {
        assert!(actual.contains(&expected), "geometry consumes {expected:?}");
    }
    Ok(())
}

#[test]
fn model_overview_inline_geometry_excludes_encrypted_companion_candidates() -> TestResult {
    let install = Install::new(vec![
        TestEntry::zstd(MODEL, TestModel::cube().single_file().cgf()),
        TestEntry::zstd(BASE, b"corrupt base".to_vec()).encrypted(),
        TestEntry::zstd(LOD, b"corrupt LOD".to_vec()).encrypted(),
    ])?;
    let mut server = install.serve(&["--archive", "LIVE"])?;
    let overview = server.ok("get_model_info", &json!({"path": MODEL}))?;
    assert_eq!(
        overview.get("geometry"),
        Some(&Value::Null),
        "the selected geometry is in the primary file",
    );
    assert_marker(field(&overview, "geometry")?, false);
    assert_eq!(
        geometry_uses(&overview)?,
        [(MODEL, "selector", "typeId")],
        "the encrypted candidates supplied no data to this field",
    );
    Ok(())
}

fn geometry_uses(model: &Value) -> TestResult<Vec<(&str, &str, &str)>> {
    let sources = model
        .pointer("/provenance/sources")
        .and_then(Value::as_array)
        .ok_or("bound physical sources")?;
    let mut actual = Vec::new();
    for used in uses(model, "geometry")? {
        let source = sources
            .iter()
            .find(|row| row.get("id") == used.get("source"))
            .ok_or("geometry use has a physical Entry")?;
        let path = source
            .pointer("/path/value")
            .and_then(Value::as_str)
            .ok_or("Entry path")?;
        let role = used["role"].as_str().ok_or("use role")?;
        let field = used
            .pointer("/location/field")
            .and_then(Value::as_str)
            .ok_or("exact source field")?;
        actual.push((path, role, field));
    }
    Ok(actual)
}
