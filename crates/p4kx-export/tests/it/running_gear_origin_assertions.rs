// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_extraction::{FieldOrigins, FieldPath};
use serde_json::Value;

use crate::commodity_v3_fixture::TestResult;

pub(super) fn verify_gear_origins(
    value: &Value,
    expected: &Value,
    standalone: &FieldOrigins,
) -> TestResult {
    let fields = expected.as_object().ok_or("running gear origins")?;
    let mut paths = BTreeSet::new();
    if !value.is_null() {
        collect_gear_paths(value, "", &mut paths);
    }
    assert_eq!(
        paths,
        fields.keys().cloned().collect(),
        "each emitted wheel field has exactly one origin"
    );
    for (path, origin) in fields {
        let key = FieldPath::parse(&format!("/runningGear{path}"))?;
        let actual = standalone
            .get(&key)
            .ok_or("missing standalone gear field")?;
        assert_eq!(&serde_json::to_value(actual)?, origin, "{path}");
    }
    Ok(())
}

fn collect_gear_paths(value: &Value, path: &str, paths: &mut BTreeSet<String>) {
    match value {
        Value::Object(object) if !object.is_empty() => {
            for (name, child) in object {
                collect_gear_paths(child, &format!("{path}/{name}"), paths);
            }
        }
        Value::Array(array) => {
            paths.insert(path.to_owned());
            for (index, child) in array.iter().enumerate() {
                collect_gear_paths(child, &format!("{path}/{index}"), paths);
            }
        }
        _ => {
            paths.insert(path.to_owned());
        }
    }
}
