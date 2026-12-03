// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use serde_json::Value;

use super::TestResult;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Issues {
    pub(crate) owner: bool,
    pub(crate) dependency: bool,
}

/// Projects one Full Ship in place and records the physical owner's field gaps.
pub(crate) fn project(row: &mut Value) -> TestResult<Issues> {
    let fields = row.as_object_mut().ok_or("expected a Full Ship object")?;
    let variant = fields.remove("variantOf").ok_or("missing Ship decision")?;
    let (variant, variant_incomplete) = decision(variant)?;
    let mut incomplete = false;
    for cell in fields.values_mut() {
        incomplete |= has_gap(cell)?;
        super::project_full_value(cell)?;
    }
    fields.insert("variantOf".into(), variant);
    Ok(Issues {
        owner: incomplete || variant_incomplete,
        dependency: incomplete,
    })
}

fn has_gap(value: &Value) -> TestResult<bool> {
    match value {
        Value::Array(rows) => {
            for row in rows {
                if has_gap(row)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Value::Object(fields) => {
            let mut gap = if fields.contains_key("containsEncryptedSource") {
                !fields
                    .get("sourceSetComplete")
                    .and_then(Value::as_bool)
                    .ok_or("missing Full field coverage")?
                    || matches!(
                        fields.get("state").and_then(Value::as_str),
                        Some("unreadable" | "unsupported" | "invalid")
                    )
            } else {
                false
            };
            for field in fields.values() {
                gap |= has_gap(field)?;
            }
            Ok(gap)
        }
        _ => Ok(false),
    }
}

// A pooled decision can have an encrypted marker with no local inputs.
// The independent Full replay checks the referenced source graph.
fn decision(mut value: Value) -> TestResult<(Value, bool)> {
    let fields = value
        .as_object_mut()
        .ok_or("missing Full decision object")?;
    let shared = fields
        .remove("sourceUseSetRef")
        .ok_or("missing variant set reference")?;
    if !shared.is_null()
        && shared
            .as_u64()
            .and_then(|id| u32::try_from(id).ok())
            .is_none()
    {
        return Err("invalid variant set reference".into());
    }
    let complete = fields
        .remove("sourceSetComplete")
        .and_then(|v| v.as_bool())
        .ok_or("missing variant coverage")?;
    let state = fields
        .get("state")
        .and_then(Value::as_str)
        .ok_or("missing variant state")?;
    let target = fields.get("value").ok_or("missing variant target")?;
    match state {
        "present" if complete && !shared.is_null() && target.is_object() => {}
        "absent" if complete && target.is_null() => {}
        "unreadable" if !complete && target.is_null() => {}
        _ => return Err("inconsistent Full variant decision".into()),
    }
    let mut has_inputs = !shared.is_null();
    for name in ["sourceUsesRefs", "failedSourceUseRefs"] {
        let refs = fields.remove(name).ok_or("missing variant source list")?;
        let refs = refs.as_array().ok_or("invalid variant source list")?;
        has_inputs |= name == "sourceUsesRefs" && !refs.is_empty();
        let mut seen = BTreeSet::new();
        if refs.iter().any(|id| {
            id.as_str()
                .is_none_or(|id| id.is_empty() || !seen.insert(id))
        }) || (name == "failedSourceUseRefs" && complete && !refs.is_empty())
        {
            return Err("invalid variant source references".into());
        }
    }
    let marker = fields
        .get("containsEncryptedSource")
        .ok_or("missing variant marker")?;
    if (!marker.is_boolean() && !marker.is_null())
        || (complete && marker.is_null())
        || (!complete && marker.as_bool() == Some(false))
        || (!has_inputs && marker.as_bool() != complete.then_some(false))
    {
        return Err("invalid variant marker".into());
    }
    super::project_full_value(fields.get_mut("value").ok_or("missing variant target")?)?;
    Ok((value, !complete))
}
