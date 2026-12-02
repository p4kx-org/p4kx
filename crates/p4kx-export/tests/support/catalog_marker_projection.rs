// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{FieldOrigin, FieldOriginSeed, OriginReaderLimits};
use serde::de::{DeserializeSeed as _, Error as _};
use serde_json::{Error, Value};

/// Validates immediate Full origins and retains their encryption markers for SDK comparison.
pub(crate) fn project_full_value(value: &mut Value) -> serde_json::Result<()> {
    if value.get("containsEncryptedSource").is_some() {
        validate_full_origin(value)?;
    }
    match value {
        Value::Object(object) => {
            if object.contains_key("containsEncryptedSource") {
                object.remove("sourceUsesRefs");
                object.remove("sourceSetComplete");
            }
            for child in object.values_mut() {
                project_full_value(child)?;
            }
        }
        Value::Array(children) => {
            for child in children {
                project_full_value(child)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn validate_full_origin(value: &Value) -> serde_json::Result<()> {
    let uses = value["sourceUsesRefs"]
        .as_array()
        .ok_or_else(|| Error::custom("missing Full source-use array"))?;
    // The row is already decoded. Bound the reader to the metadata visible in this field.
    let metadata_bytes = uses
        .iter()
        .try_fold(size_of::<FieldOrigin>(), |budget, entry| {
            budget
                .checked_add(size_of::<String>())?
                .checked_add(entry.as_str()?.len())
        })
        .ok_or_else(|| Error::custom("invalid Full source-use array"))?;
    FieldOriginSeed::new(OriginReaderLimits {
        fields: 1,
        metadata_bytes,
        path_bytes: 0,
        field_uses: uses.len(),
        reference_bytes: metadata_bytes,
    })
    .deserialize(value)?;
    Ok(())
}
