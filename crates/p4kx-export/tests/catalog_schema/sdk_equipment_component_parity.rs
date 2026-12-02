// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_export::catalog_queries::equipment::EquipmentSnapshot;
use serde::Serialize;
use serde_json::Value;

use super::TestResult;
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

pub(super) fn parity<Row: Serialize, Dependencies>(
    dataset: &str,
    snapshot: &EquipmentSnapshot<'_, Row, Dependencies>,
    catalog: &Value,
) -> TestResult<()> {
    let expected = catalog
        .pointer(dataset)
        .ok_or("canonical physical component dataset")?;
    assert_eq!(
        serde_json::to_value(snapshot.availability())?,
        expected["availability"],
        "SDK and Catalog agree on source-family availability for {dataset}"
    );
    let mut expected = expected["rows"].clone();
    let mut actual = serde_json::to_value(snapshot.rows())?;
    omit_document_local_ids(&mut expected);
    omit_document_local_ids(&mut actual);
    assert_eq!(
        actual, expected,
        "canonical values and origin flags for {dataset}"
    );
    Ok(())
}

fn omit_document_local_ids(value: &mut Value) {
    match value {
        Value::Array(values) => values.iter_mut().for_each(omit_document_local_ids),
        Value::Object(object) => {
            object.remove("sourceUsesRefs");
            object.values_mut().for_each(omit_document_local_ids);
        }
        _ => {}
    }
}

pub(super) fn marker_parity<Row: Serialize, Dependencies>(
    dataset: &str,
    snapshot: &EquipmentSnapshot<'_, Row, Dependencies>,
    catalog: &FixtureCatalogs,
) -> TestResult {
    assert_marker_inventory(snapshot.source_inventory());
    marker_rows(dataset, snapshot.availability(), snapshot.rows(), catalog)
}

pub(super) fn marker_rows<Row: Serialize>(
    dataset: &str,
    availability: DatasetAvailability,
    rows: &[Row],
    catalog: &FixtureCatalogs,
) -> TestResult {
    let canonical = catalog
        .markers
        .pointer(dataset)
        .ok_or("canonical equipment dataset")?;
    assert_eq!(
        serde_json::json!({"availability": availability, "rows": rows}),
        *canonical,
        "all marker fields and physical rows at {dataset}"
    );
    for index in 0..rows.len() {
        catalog.assert_row_sources(&format!("{dataset}/rows/{index}"))?;
    }
    Ok(())
}
