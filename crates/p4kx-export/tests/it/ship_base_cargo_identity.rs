// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use serde_json::Value;

use super::{TestResult, references};

pub(super) fn verify_grid_guid_origin(
    row: &Value,
    uses: &BTreeMap<&str, &Value>,
    index: usize,
    grid_index: &str,
    container_index: &str,
) -> TestResult {
    let address = format!("/cargo/grids/{index}/guid");
    let origin = row["fieldOrigins"]
        .get(address.as_str())
        .ok_or("grid GUID origin")?;
    assert_eq!(
        origin.get("containsEncryptedSource"),
        Some(&Value::Null),
        "an unrelated encrypted vehicle file cannot mark grid identity"
    );
    assert_eq!(
        origin.get("sourceSetComplete").and_then(Value::as_bool),
        Some(false),
        "unobserved grid ancestry leaves the identity evidence incomplete"
    );
    let mut payload = false;
    let mut attachment = false;
    for reference in references(origin)? {
        let usage = uses.get(reference).ok_or("grid GUID source use")?;
        let namespace = usage.pointer("/location/namespace").and_then(Value::as_str);
        let field = usage.pointer("/location/field").and_then(Value::as_str);
        let record = usage.pointer("/location/indices/0").and_then(Value::as_str);
        let role = usage.get("role").and_then(Value::as_str);
        assert_ne!(
            record,
            Some(container_index),
            "the storage capacity's Record cannot supply grid identity"
        );
        if namespace == Some("dataforgeRecordHeader") && record == Some(grid_index) {
            payload |= field == Some("guid") && role == Some("payload");
            attachment |= field == Some("recordIndex") && role == Some("selector");
        }
    }
    assert!(
        payload,
        "the selected grid's own physical GUID supplies its output"
    );
    assert!(
        attachment,
        "the same physical grid was selected by the mount"
    );
    Ok(())
}

pub(super) fn verify_grid_mount_fields(
    row: &Value,
    uses: &BTreeMap<&str, &Value>,
    index: usize,
    grid_index: &str,
) -> TestResult {
    let grid = row
        .pointer(&format!("/cargo/grids/{index}"))
        .ok_or("selected CargoGrid")?;
    let port = grid.get("port").ok_or("selected CargoGrid port")?;
    let configuration_guid = grid.get("guid").ok_or("selected CargoGrid GUID")?;
    let (loadout_index, mount) = row
        .get("loadout")
        .and_then(Value::as_array)
        .ok_or("default Loadout")?
        .iter()
        .enumerate()
        .find(|(_, entry)| {
            entry.get("port") == Some(port) && entry.get("guid") == Some(configuration_guid)
        })
        .ok_or("matching CargoGrid mount")?;
    let fields = row.get("fieldOrigins").ok_or("ShipBase field origins")?;
    for field in ["port", "className"] {
        assert_eq!(
            mount.get(field).ok_or("Loadout mount field")?,
            grid.get(field).ok_or("CargoGrid mount field")?,
            "{field} belongs to the selected Loadout occurrence"
        );
        let loadout = format!("/loadout/{loadout_index}/{field}");
        let grid = format!("/cargo/grids/{index}/{field}");
        let expected = references(fields.get(loadout.as_str()).ok_or("Loadout field origin")?)?;
        let actual = references(fields.get(grid.as_str()).ok_or("cargo field origin")?)?;
        assert!(
            expected.iter().all(|reference| actual.contains(reference)),
            "{field} keeps the reference-bearing Loadout occurrence inputs"
        );
        assert!(
            has_header_use(&actual, uses, grid_index, "recordIndex", "selector"),
            "the selected grid Record is the terminal mount for {field}"
        );
        if field == "className" {
            assert!(
                has_header_use(&actual, uses, grid_index, "recordName", "conversion"),
                "the actual grid RecordName supplies the class name"
            );
        }
    }
    Ok(())
}

fn has_header_use(
    references: &[&str],
    uses: &BTreeMap<&str, &Value>,
    index: &str,
    field: &str,
    role: &str,
) -> bool {
    references
        .iter()
        .filter_map(|reference| uses.get(reference))
        .any(|usage| {
            usage.pointer("/location/namespace").and_then(Value::as_str)
                == Some("dataforgeRecordHeader")
                && usage.pointer("/location/indices/0").and_then(Value::as_str) == Some(index)
                && usage.pointer("/location/field").and_then(Value::as_str) == Some(field)
                && usage.get("role").and_then(Value::as_str) == Some(role)
        })
}

pub(super) fn verify_absent_container(row: &Value, uses: &BTreeMap<&str, &Value>) -> TestResult {
    const ADDRESS: &str = "/cargo/grids/0/container";
    assert_eq!(
        row.pointer(ADDRESS),
        Some(&Value::Null),
        "a grid without a storage declaration still emits a null container"
    );
    let origin = row["fieldOrigins"]
        .get(ADDRESS)
        .ok_or("null container origin")?;
    assert_eq!(
        origin.get("containsEncryptedSource"),
        Some(&Value::Null),
        "missing route coverage keeps an unencrypted grid's container marker unknown"
    );
    assert_eq!(
        origin.get("sourceSetComplete"),
        Some(&Value::Bool(false)),
        "the null result cannot certify the full mount route"
    );
    for reference in references(origin)? {
        let usage = uses.get(reference).ok_or("container source use")?;
        assert_ne!(
            usage.get("role").and_then(Value::as_str),
            Some("payload"),
            "an absent container has no payload, including a mount selector"
        );
    }
    Ok(())
}
