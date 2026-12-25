// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::Value;

use super::TestResult;

pub(super) fn assert_fields(
    fields: &Value,
    inventory: &Value,
    address: &str,
    ratio: &str,
) -> TestResult {
    let common = super::resolve(fields, &format!("{address}/origin"), inventory)?;
    for (field, role, expected) in [
        ("part", "payload", ["name"].as_slice()),
        ("health", "conversion", &["damageMax"]),
        ("damage", "conversion", &["damageMax", ratio]),
    ] {
        let path = format!("{address}/{field}");
        let uses = super::resolve(fields, &path, inventory)?;
        let (selectors, operands): (Vec<_>, Vec<_>) = uses
            .into_iter()
            .partition(|usage| usage.get("role").and_then(Value::as_str) == Some("selector"));
        assert_eq!(
            selectors, common,
            "each field keeps the exact ordered threshold selection at {path}"
        );
        let mut names = Vec::new();
        for operand in operands {
            assert_eq!(
                operand.get("role").and_then(Value::as_str),
                Some(role),
                "operand role at {path}"
            );
            names.push(
                operand
                    .pointer("/location/field")
                    .and_then(Value::as_str)
                    .ok_or("threshold operand name")?,
            );
        }
        names.sort_unstable();
        assert_eq!(names, expected, "only the selected operands at {path}");
    }
    Ok(())
}
