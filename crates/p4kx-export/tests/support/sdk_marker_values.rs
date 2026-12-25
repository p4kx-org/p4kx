// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde::Serialize;
use serde_json::Value;

pub(crate) fn check(
    checked: &[impl Serialize],
    values: &[impl Serialize],
) -> Result<(), Box<dyn std::error::Error>> {
    let mut expected = serde_json::to_value(checked)?;
    let fields = replace_markers(&mut expected);
    assert_eq!(fields > 0, !checked.is_empty(), "checked fields");
    assert_eq!(
        serde_json::to_value(values)?,
        expected,
        "all selected fields"
    );
    Ok(())
}

fn replace_markers(value: &mut Value) -> usize {
    match value {
        Value::Array(rows) => rows.iter_mut().map(replace_markers).sum(),
        Value::Object(fields) => {
            if fields.contains_key("defaultAttachments") {
                fields.remove("defaultAttachmentsComplete");
            }
            let found = fields.remove("containsEncryptedSource").is_some();
            if found {
                fields.insert("evidence".into(), Value::from("unassessed"));
            }
            usize::from(found) + fields.values_mut().map(replace_markers).sum::<usize>()
        }
        _ => 0,
    }
}
