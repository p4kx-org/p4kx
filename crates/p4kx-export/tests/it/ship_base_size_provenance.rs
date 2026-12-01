// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::{DataForge, Step};
use serde_json::Value;

use super::{TestResult, by_id, references};

pub(super) fn verify_size_origins(
    rows: &[Value],
    whole: &Value,
    forge: &DataForge<'_>,
) -> TestResult {
    let uses = by_id(whole, "uses")?;
    for (class, size, complete, marker) in [
        ("ACME_Alpha", Some(3), true, Some(false)),
        ("ACME_Ground", None, true, Some(false)),
        ("ACME_UnreadableSize", None, false, None),
    ] {
        let row = rows
            .iter()
            .find(|row| row["className"] == class)
            .ok_or("fixture Ship")?;
        let address = if size.is_some() {
            "/size/value"
        } else {
            "/size"
        };
        assert_eq!(
            row.pointer(address),
            Some(&serde_json::json!(size)),
            "{class}"
        );
        let origin = row["fieldOrigins"].get(address).ok_or("size origin")?;
        assert_eq!(origin["sourceSetComplete"], complete, "{class}");
        assert_eq!(
            origin["containsEncryptedSource"],
            serde_json::json!(marker),
            "{class}"
        );
        let owner = row["recordIndex"].as_u64().ok_or("physical Ship owner")?;
        let original_size = size_ordinal(forge, u32::try_from(owner)?)?;
        let owner = owner.to_string();
        let mut found_size = false;
        for reference in references(origin)? {
            let usage = uses.get(reference).ok_or("size source use")?;
            if usage.pointer("/location/namespace") == Some(&Value::from("dataforgeValue")) {
                assert_eq!(
                    usage.pointer("/location/indices/0").and_then(Value::as_str),
                    Some(owner.as_str()),
                    "{class}"
                );
                found_size |= usage.get("role").and_then(Value::as_str) == Some("payload")
                    && usage.pointer("/location/field").and_then(Value::as_str) == Some("$value")
                    && usage.pointer("/location/indices/1").and_then(Value::as_str)
                        == original_size.as_deref();
            }
        }
        assert_eq!(
            found_size,
            size.is_some(),
            "{class} retains only an actual size supplier"
        );
        verify_size_descriptors(row, &uses, class, size, &owner, original_size.as_deref())?;
    }
    Ok(())
}

fn verify_size_descriptors(
    row: &Value,
    uses: &BTreeMap<&str, &Value>,
    class: &str,
    size: Option<i32>,
    owner: &str,
    original_size: Option<&str>,
) -> TestResult {
    for field in ["file", "kind", "field"] {
        let address = format!("/size/source/{field}");
        let origin = row["fieldOrigins"].get(&address);
        let Some(size) = size else {
            assert!(origin.is_none(), "{class} has no size source object");
            continue;
        };
        let origin = origin.ok_or("size source descriptor origin")?;
        assert_eq!(origin["containsEncryptedSource"], false, "{address}");
        assert_eq!(origin["sourceSetComplete"], true, "{address}");
        let mut selected = false;
        let mut named = false;
        for reference in references(origin)? {
            let usage = uses.get(reference).ok_or("size descriptor source use")?;
            assert_ne!(usage["role"], "payload", "{address} describes size {size}");
            assert_eq!(
                usage.pointer("/location/indices/0").and_then(Value::as_str),
                Some(owner),
                "{address}"
            );
            let namespace = usage.pointer("/location/namespace").and_then(Value::as_str);
            let original_field = usage.pointer("/location/field").and_then(Value::as_str);
            selected |= namespace == Some("dataforgeValue")
                && original_field == Some("$value")
                && usage.pointer("/location/indices/1").and_then(Value::as_str) == original_size
                && usage["role"] == "selector";
            named |= namespace == Some("dataforgeRecordHeader")
                && original_field == Some("fileName")
                && usage["role"] == "conversion";
        }
        assert!(selected, "{address} has its original size selector");
        assert_eq!(
            named,
            field == "file",
            "only file names consume the record path"
        );
    }
    Ok(())
}

fn size_ordinal(
    forge: &DataForge<'_>,
    owner: u32,
) -> Result<Option<String>, Box<dyn std::error::Error>> {
    let tree = forge.record(owner).ok_or("original Ship")?.tree()?;
    let mut ordinal = None;
    tree.root().visit_owned_values(|visit| {
        if matches!(
            visit.steps(),
            [
                Step::Field("Components"),
                Step::Element(_),
                Step::Field("AttachDef"),
                Step::Field("Size")
            ]
        ) {
            ordinal = Some(visit.ordinal().to_string());
        }
    });
    Ok(ordinal)
}
