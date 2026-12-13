// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use serde_json::{Value, json};

pub(super) fn assert_default(markers: &Value, full: &Value) -> Result<(), Box<dyn Error>> {
    let mut expected = full.clone();
    let report = expected.as_object_mut().ok_or("media query report")?;
    let inventory = report.remove("provenance").ok_or("Full inventory")?;
    assert!(
        inventory.pointer("/uses/0").is_some(),
        "the Full report retains source uses"
    );
    let origins = report
        .get_mut("fieldOrigins")
        .and_then(Value::as_object_mut)
        .ok_or("field origins")?;
    assert!(
        !origins.is_empty(),
        "the media report addresses original fields"
    );
    for (path, field) in origins {
        let marker = field
            .get("containsEncryptedSource")
            .ok_or_else(|| format!("encryption marker for {path}"))?;
        *field = json!({"containsEncryptedSource": marker});
    }
    assert_eq!(markers, &expected, "markers preserve all original values");
    Ok(())
}
