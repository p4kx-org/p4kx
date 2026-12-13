// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::EquipmentSnapshot;
use serde::Serialize;
use serde_json::Value;

use crate::canonical_header::json::assert_canonical;
use crate::commodity_v3_fixture::TestResult;
use crate::health_origin_assertions as proof;
use crate::marker_projection::project_full_value;
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

pub(crate) fn rows<T: Serialize>(
    catalog: &FixtureCatalogs,
    path: &str,
    actual: &[T],
) -> TestResult {
    assert_canonical(actual, proof::at(&catalog.markers, path)?, path)?;
    let full = proof::rows(&catalog.full, path)?;
    assert_eq!(full.len(), actual.len(), "Full Catalog row count at {path}");
    for index in 0..actual.len() {
        original(catalog, &format!("{path}/{index}"))?;
    }
    Ok(())
}

pub(crate) fn table<T: Serialize>(
    catalog: &FixtureCatalogs,
    path: &str,
    snapshot: &EquipmentSnapshot<'_, T>,
) -> TestResult {
    assert_marker_inventory(snapshot.source_inventory());
    let member = format!("{path}/availability");
    assert_canonical(
        &snapshot.availability(),
        proof::at(&catalog.markers, &member)?,
        &member,
    )?;
    rows(catalog, &format!("{path}/rows"), snapshot.rows())
}

pub(crate) fn record<T: Serialize>(
    catalog: &FixtureCatalogs,
    path: &str,
    index_field: &str,
    index: u32,
    actual: &T,
) -> TestResult {
    selected(
        catalog,
        path,
        |row| row.pointer(index_field).and_then(Value::as_u64) == Some(u64::from(index)),
        actual,
    )
}

pub(crate) fn selected<T: Serialize>(
    catalog: &FixtureCatalogs,
    path: &str,
    predicate: impl Fn(&Value) -> bool,
    actual: &T,
) -> TestResult {
    let mut matched = proof::rows(&catalog.markers, path)?
        .iter()
        .enumerate()
        .filter(|(_, row)| predicate(row));
    let (index, expected) = matched
        .next()
        .ok_or_else(|| format!("missing selected row at {path}"))?;
    assert!(
        matched.next().is_none(),
        "unique selected identity within {path}"
    );
    assert_canonical(actual, expected, path)?;
    original(catalog, &format!("{path}/{index}"))
}

fn original(catalog: &FixtureCatalogs, path: &str) -> TestResult {
    catalog.assert_row_sources(path)?;
    let mut projected = proof::at(&catalog.full, path)?.clone();
    project_full_value(&mut projected)?;
    assert_canonical(&projected, proof::at(&catalog.markers, path)?, path)
}
