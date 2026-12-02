// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::StructValue;
use serde_json::Value;

use crate::catalog_v3_consumer::source_values::marker_source_value;
use crate::original_item_arena;
use crate::real_archive_item_components::{cell, require_state};

use super::TestResult;

pub(crate) fn verify_members(
    original: &StructValue<'_>,
    serialized_unit: &Value,
    consumed_names: &[&str],
    encrypted: Option<bool>,
) -> TestResult<usize> {
    equivalent(
        cell(serialized_unit, "sourceType")?,
        original.type_name(),
        encrypted,
    )?;
    let mut consumed = consumed_names.to_vec();
    let remaining = original.fields().iter().filter(|field| {
        let Some(index) = consumed.iter().position(|name| *name == field.name()) else {
            return true;
        };
        consumed.swap_remove(index);
        false
    });
    let arena = cell(serialized_unit, "additionalFields")?;
    original_item_arena::compare_markers(remaining, arena, encrypted)
}

pub(super) fn marked(carrier: &Value, encrypted: Option<bool>) -> TestResult<Option<&Value>> {
    let value = marker_source_value(carrier)?;
    if value.is_some() && carrier.get("containsEncryptedSource") != Some(&Value::from(encrypted)) {
        return Err("original DataForge encryption marker differs".into());
    }
    Ok(value)
}

pub(super) fn present(carrier: &Value, encrypted: Option<bool>) -> TestResult<&Value> {
    marked(carrier, encrypted)?.ok_or_else(|| "required original source value".into())
}

pub(super) fn state(carrier: &Value, expected: &str) -> TestResult {
    marker_source_value(carrier)?;
    require_state(carrier, expected)
}

pub(super) fn equivalent(
    carrier: &Value,
    expected: impl Into<Value>,
    encrypted: Option<bool>,
) -> TestResult {
    if present(carrier, encrypted)? != &expected.into() {
        return Err("original source value differs".into());
    }
    Ok(())
}
