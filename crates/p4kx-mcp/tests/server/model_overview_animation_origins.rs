// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{TestAnimation, TestEntry, TestModel, TestTrack};
use serde_json::{Value, json};

use super::{MODEL, field, uses};
use crate::support::{Install, TestResult};

#[test]
fn unread_animation_counts_use_the_failed_entry_path_without_its_payload() -> TestResult {
    const BAD_KEYS: &str = "Data/bad.caf";
    const BAD_CONTAINER: &str = "Data/broken.caf";
    let failed = TestAnimation::new("bad.caf", 30).track(
        TestTrack::new(1)
            .rotation_code(0x99)
            .rotations(&[(0, [0.0, 0.0, 0.0, 1.0])]),
    );
    let install = Install::new(vec![
        TestEntry::stored(MODEL, TestModel::cube().single_file().cgf()),
        TestEntry::stored(BAD_KEYS, failed.caf()).encrypted(),
        TestEntry::stored(BAD_CONTAINER, [0, 1, 2, 3]).encrypted(),
    ])?;
    let mut server = install.serve(&["--archive", "LIVE"])?;
    let model = server.ok("get_model_info", &json!({"path": MODEL}))?;
    assert_eq!(
        model["counts"]["animations"], 0,
        "both readers rejected their source"
    );
    assert_eq!(
        model["counts"]["unread_animations"], 2,
        "both failed entries are reported"
    );
    let path = "counts/unread_animations";
    assert_eq!(
        field(&model, path)?["containsEncryptedSource"],
        Value::Null,
        "failed payloads do not taint the count"
    );
    for failed in [BAD_KEYS, BAD_CONTAINER] {
        let entry = assert_failed_path(&model, path, failed, "selector")?;
        assert!(
            uses(&model, "counts/animations")?
                .iter()
                .all(|site| site.get("source") != entry.get("id")),
            "a failed payload cannot supply a successful clip: {failed}",
        );
    }

    let page = server.ok(
        "list_model_items",
        &json!({"path": MODEL, "section": "unread_animations"}),
    )?;
    for (index, failed) in [BAD_KEYS, BAD_CONTAINER].into_iter().enumerate() {
        let source = page["items"][index]["source"]
            .as_str()
            .ok_or("unread source label")?;
        assert_eq!(source.replace('\\', "/"), failed, "retained source order");
        assert_failed_path(&page, &format!("items/{index}/source"), failed, "payload")?;
        assert!(
            uses(&page, &format!("items/{index}/reason"))?.is_empty(),
            "a failed source has no retained reason bytes",
        );
    }
    Ok(())
}

fn assert_failed_path<'a>(
    reply: &'a Value,
    output: &str,
    failed: &str,
    role: &str,
) -> TestResult<&'a Value> {
    let sources = reply
        .pointer("/provenance/sources")
        .and_then(Value::as_array)
        .ok_or("physical sources")?;
    let entry = sources
        .iter()
        .find(|source| {
            source
                .pointer("/path/value")
                .and_then(Value::as_str)
                .is_some_and(|path| path.replace('\\', "/") == failed)
        })
        .ok_or("failed entry directory observation")?;
    let sites = uses(reply, output)?;
    let located: Vec<_> = sites
        .into_iter()
        .filter(|site| site.get("source") == entry.get("id"))
        .collect();
    let [original] = located.as_slice() else {
        return Err("only one directory observation may come from the failed entry".into());
    };
    assert_eq!(
        original["scope"], "archiveDirectoryMetadata",
        "the directory supplied the path"
    );
    assert_eq!(
        original.pointer("/location/field"),
        Some(&json!("path")),
        "the selected directory fact"
    );
    assert_eq!(
        original["role"], role,
        "the attempted entry is identified by its path"
    );
    Ok(entry)
}
