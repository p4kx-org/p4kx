// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{ArchiveBuilder, TestEntry, TestTextureFormat};

use super::{HEADER, TestResult, p4kx, texture};

#[test]
fn info_json_keeps_encrypted_alpha_receipts_separate_from_the_color_header() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = dir.path().join("Data.p4k");
    let dds = texture().alpha(TestTextureFormat::R8);
    let tail = dds.alpha_tail().ok_or("alpha fixture")?;
    let tail_path = format!("{HEADER}.a");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(HEADER, dds.header_bytes()))
        .entry(TestEntry::stored(&tail_path, tail.header_bytes()).encrypted())
        .write_to(&archive)?;
    let info = crate::query_profiles::checked_full(
        p4kx()?
            .args(["texture", "info", "--json"])
            .arg(&archive)
            .arg(HEADER),
        0,
        |report| crate::query_profiles::retain_field_markers(report, "field_origins", "provenance"),
    )?;
    let fields = info.get("field_origins").ok_or("per-field evidence")?;
    for (field, expected) in [
        ("/width", false),
        ("/source_metadata/raw/dx10/misc_flags2", false),
        ("/alpha_tail", true),
        ("/alpha_tail/format", true),
        ("/alpha_tail/source_metadata/normalized/width", true),
    ] {
        assert_eq!(
            fields
                .get(field)
                .and_then(|origin| origin.get("containsEncryptedSource")),
            Some(&serde_json::json!(expected)),
            "encryption marker for {field}"
        );
    }
    check_alpha_tail_origin(&info, &tail_path)?;
    assert_eq!(
        info.pointer("/alpha_tail/source_metadata/raw/magic_present"),
        Some(&serde_json::json!(false)),
        "alpha raw header is exported independently"
    );
    Ok(())
}

fn check_alpha_tail_origin(info: &serde_json::Value, tail_path: &str) -> TestResult {
    let aggregate = info
        .pointer("/field_origins/~1alpha_tail")
        .ok_or("aggregate alpha origin")?;
    assert_eq!(
        aggregate.get("sourceSetComplete"),
        Some(&serde_json::Value::Bool(true)),
        "readable tail origin"
    );
    let refs = aggregate
        .get("sourceUsesRefs")
        .and_then(serde_json::Value::as_array)
        .ok_or("aggregate alpha source references")?;
    let tail_source = info
        .pointer("/provenance/sources")
        .and_then(serde_json::Value::as_array)
        .ok_or("physical sources")?
        .iter()
        .find(|source| {
            source
                .pointer("/path/value")
                .and_then(serde_json::Value::as_str)
                == Some(tail_path)
        })
        .and_then(|source| source.get("id"))
        .ok_or("original alpha entry identity")?;
    let mut payloads = info
        .pointer("/provenance/uses")
        .and_then(serde_json::Value::as_array)
        .ok_or("observed uses")?
        .iter()
        .filter(|site| {
            site.get("scope").and_then(serde_json::Value::as_str) == Some("payload")
                && site.get("id").is_some_and(|id| refs.contains(id))
        })
        .peekable();
    assert!(
        payloads.peek().is_some() && payloads.all(|site| site.get("source") == Some(tail_source)),
        "only the selected alpha header contributes payload to the aggregate"
    );
    Ok(())
}
