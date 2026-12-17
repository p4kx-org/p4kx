// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::{Value, json};

use super::TestResult;

pub(super) fn missing_template_diagnostic() -> Value {
    json!({
        "kind": "verifiedMissingTemplateTarget",
        "targetGuid": {
            "state": "present",
            "value": "11111111-1111-1111-1111-111111111111",
            "containsEncryptedSource": true
        }
    })
}

pub(super) fn array<'a>(data: &'a Value, name: &str) -> TestResult<&'a [Value]> {
    data.get(name)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| format!("expected array {name}").into())
}

pub(super) fn check_text(
    row: &Value,
    field: &str,
    texts: &Value,
    english: &str,
    german: Option<&str>,
    original_key: &str,
) -> TestResult {
    let field = row.get(field).ok_or("selected projected text")?;
    let reference = field
        .pointer("/key/value")
        .ok_or("protected text reference")?;
    let definition = array(texts, "gameTexts")?
        .iter()
        .find(|definition| definition.pointer("/id/value") == Some(reference))
        .ok_or("selected key in the protected text table")?;
    let key = definition.pointer("/key/value").and_then(Value::as_str);
    assert_eq!(
        key.and_then(|key| key.strip_prefix('@')),
        Some(original_key)
    );
    assert_eq!(
        field
            .pointer("/key/containsEncryptedSource")
            .and_then(Value::as_bool),
        Some(true)
    );
    assert!(field.get("itemTokens").is_none());
    for (language, expected) in [("en", Some(english)), ("de", german)] {
        let translated = field
            .pointer(&format!("/translations/{language}"))
            .ok_or("canonical per-contract translation")?;
        let source = definition
            .pointer(&format!("/translations/value/{language}/displayText"))
            .ok_or("protected translation closure")?;
        for result in [translated, source] {
            assert_eq!(result.get("value").and_then(Value::as_str), expected);
            assert_eq!(
                result.get("state").and_then(Value::as_str),
                Some(if expected.is_some() {
                    "present"
                } else {
                    "absent"
                })
            );
            assert!(result.get("sourceUses").is_none());
        }
    }
    Ok(())
}
