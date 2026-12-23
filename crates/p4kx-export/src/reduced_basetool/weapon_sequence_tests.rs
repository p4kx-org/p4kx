// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::Value;

use super::{TestResult, fixture};

#[test]
fn sequence_timing_follows_each_child_even_when_the_link_is_null() -> TestResult {
    let table = super::table(fixture::Ranges::Present)?;
    let owner = table.pointer("/rows/0").ok_or("weapon")?;
    let node = super::action(owner, owner, "/fireActions/value/3/value")?;
    assert_eq!(
        node.pointer("/kind/value/mode/value"),
        Some(&Value::from("Automatically"))
    );
    let steps = node
        .pointer("/kind/value/sequenceEntries/value")
        .and_then(Value::as_array)
        .ok_or("sequence entries")?;
    let [first, second, empty] = steps.as_slice() else {
        return Err("three ordered sequence entries".into());
    };
    for (step, delay, unit, count, rate) in [
        (first, 750.0, "RPM", 2, Some(500)),
        (second, 0.25, "Seconds", 1, Some(600)),
        (empty, 0.0, "Seconds", -1, None),
    ] {
        let entry = step.get("value").ok_or("entry")?;
        assert_eq!(
            entry.pointer("/delay/value/finite"),
            Some(&Value::from(delay))
        );
        assert_eq!(entry.pointer("/unit/value"), Some(&Value::from(unit)));
        assert_eq!(
            entry.pointer("/repetitions/value"),
            Some(&Value::from(count))
        );
        for key in ["delay", "unit", "repetitions"] {
            assert_eq!(
                entry.pointer(&format!("/{key}/containsEncryptedSource")),
                Some(&Value::Bool(true))
            );
        }
        if let Some(rate) = rate {
            let child = super::action(owner, entry, "/weaponAction/value")?;
            assert_eq!(
                child.pointer("/kind/value/fireRate/value"),
                Some(&Value::from(rate))
            );
            assert_eq!(
                child.get("sourceValueOrdinal"),
                entry.get("actionSourceValueOrdinal")
            );
        } else {
            assert_eq!(entry.get("actionSourceValueOrdinal"), Some(&Value::Null));
        }
    }
    Ok(())
}
