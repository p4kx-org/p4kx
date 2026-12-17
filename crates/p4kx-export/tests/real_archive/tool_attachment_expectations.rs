// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::{Value, json};

use super::TestResult;

pub(super) const SALVAGE_REPAIR: u32 = 111_094;
pub(super) const GRAPPLE: u32 = 111_099;

fn check_field(row: &Value, path: &str, expected: &Value) {
    assert_eq!(row.pointer(path), Some(expected), "attachment field {path}");
}

pub(super) fn check_salvage_repair(details: &Value) -> TestResult {
    check_field(details, "/defaultAttachmentsComplete", &Value::Bool(true));
    check_field(details, "/unplacedAttachments", &json!([]));
    let mounts = details
        .get("defaultAttachments")
        .and_then(Value::as_array)
        .ok_or("salvage repair defaults")?;
    assert_eq!(mounts.len(), 2, "one energy and one salvage default");
    for (port, magazine, ammo, kind) in [
        ("magazine_attach", 81_934, 84_963, "primary"),
        ("canister_attach", 81_928, 85_007, "none"),
    ] {
        let mount = mounts
            .iter()
            .find(|mount| mount.pointer("/portName/value").and_then(Value::as_str) == Some(port))
            .ok_or_else(|| format!("missing default on {port}"))?;
        check_field(mount, "/magazineRecordIndex/value", &json!(magazine));
        check_field(mount, "/ammoRecordIndex/value", &json!(ammo));
        check_field(mount, "/declaredContainer", &json!({"type": kind}));
    }
    Ok(())
}

pub(super) fn check_grapple(details: &Value) -> TestResult {
    check_field(details, "/defaultAttachmentsComplete", &Value::Bool(false));
    check_field(details, "/defaultAttachments", &json!([]));
    let unplaced = details
        .get("unplacedAttachments")
        .and_then(Value::as_array)
        .ok_or("grapple placement gaps")?;
    let [entry] = unplaced.as_slice() else {
        return Err("only the nonempty grapple entry is unplaced".into());
    };
    check_field(entry, "/portName/value", &json!("grapple_attach"));
    check_field(
        entry,
        "/entityClassName/value",
        &json!("grin_multitool_01_grapple"),
    );
    check_field(entry, "/entityClassReference", &Value::Null);
    check_field(
        entry,
        "/reasons",
        &json!(["undeclaredPort", "unknownEntity"]),
    );
    Ok(())
}
