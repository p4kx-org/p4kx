// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_export::{CatalogOptions, build_catalog};
use p4kx_extraction::Archive;
use serde_json::{Value, json};

use super::{ALTERNATIVES, TestResult, build, raw_orders};
use crate::health_origin_assertions as proof;

pub(super) fn values(
    mut orders: Vec<Value>,
    full: bool,
    encrypted: bool,
) -> Result<Vec<Value>, Box<dyn Error>> {
    for order in &mut orders {
        let map = order
            .as_object_mut()
            .ok_or("order")?
            .remove("fieldOrigins")
            .ok_or("field origins")?;
        let mut origins = map.as_object().ok_or("origin map")?.clone();
        check_fields(order, "", &mut origins, full, encrypted)?;
        assert!(origins.is_empty(), "all evidence addresses emitted fields");
    }
    Ok(orders)
}

fn check_fields(
    value: &Value,
    path: &str,
    origins: &mut serde_json::Map<String, Value>,
    full: bool,
    encrypted: bool,
) -> TestResult {
    if !path.is_empty() {
        let proof = origins
            .remove(path)
            .ok_or_else(|| format!("missing evidence at {path}"))?;
        if full {
            assert_eq!(
                proof::at(&proof, "/containsEncryptedSource")?,
                encrypted,
                "{path}"
            );
            assert_eq!(proof::at(&proof, "/sourceSetComplete")?, true, "{path}");
            assert!(
                !proof::rows(&proof, "/sourceUsesRefs")?.is_empty(),
                "{path}"
            );
        } else {
            assert_eq!(
                proof,
                json!({"containsEncryptedSource":encrypted}),
                "{path}"
            );
        }
    }
    match value {
        Value::Object(fields) => {
            for (name, child) in fields {
                check_fields(child, &format!("{path}/{name}"), origins, full, encrypted)?;
            }
        }
        Value::Array(items) => {
            for (index, child) in items.iter().enumerate() {
                check_fields(child, &format!("{path}/{index}"), origins, full, encrypted)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn payload<'a>(
    catalog: &'a Value,
    order: &Value,
    field: &str,
) -> Result<&'a Value, Box<dyn Error>> {
    let path = format!("/requirements/0/options/0/0/{field}");
    let origin = proof::at(order, "/fieldOrigins")?
        .get(path)
        .ok_or("quantity evidence")?;
    let uses = proof::uses(catalog, origin)?;
    let mut payloads = uses
        .into_iter()
        .filter(|used| used.get("role").and_then(Value::as_str) == Some("payload"));
    let payload = payloads.next().ok_or("missing quantity input")?;
    assert!(
        payloads.next().is_none(),
        "no other quantity or sibling contributes"
    );
    proof::source(catalog, payload)?;
    proof::at(payload, "/location")
}

#[test]
fn repeated_names_preserve_the_physical_quantity_and_slot() -> TestResult {
    let (_, catalog) = build()?;
    let [first, second, third, fourth] = raw_orders(&catalog, ALTERNATIVES, None)? else {
        return Err("four alternatives".into());
    };
    for (left, right) in [(first, second), (third, fourth)] {
        let min = payload(&catalog, left, "minScu")?;
        assert_ne!(min, payload(&catalog, right, "minScu")?, "separate slots");
        assert_ne!(
            min,
            payload(&catalog, left, "maxScu")?,
            "separate columns with identical values"
        );
    }
    Ok(())
}

#[test]
fn encrypted_title_does_not_taint_plain_orders() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = Archive::open_with_key(
        crate::hauling_fixture::write_encrypted_title(dir.path())?,
        Some(p4kx_testkit::test_key()),
    )?;
    let options =
        CatalogOptions::new(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_792_000_000));
    let catalog: Value =
        serde_json::from_slice(build_catalog(&archive, options.with_full_provenance())?.json())?;
    let orders = raw_orders(&catalog, ALTERNATIVES, None)?;
    assert_eq!(
        values(orders.to_vec(), true, false)?,
        super::alternative_orders()
    );
    super::compact(&archive, false)
}
