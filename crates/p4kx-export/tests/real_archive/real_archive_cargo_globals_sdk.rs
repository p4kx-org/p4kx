// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_export::Kind;
use p4kx_export::catalog_queries::equipment::EquipmentSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
};
use p4kx_extraction::{Archive, Build, DataForgeEntry};
use serde::Serialize;
use serde_json::Value;

use super::TestResult;
use crate::catalog_v3_consumer;
use crate::real_archive_catalog_table_parity::{
    first_difference, project_full_value, require_marker_inventory, wire_row,
};

#[path = "real_archive_cargo_globals_complete_catalog.rs"]
pub(crate) mod complete_catalog;

pub(super) fn verify(archive: &Archive, entry: &DataForgeEntry, catalog: &Value) -> TestResult {
    let loading = catalog_v3_consumer::rows(catalog, Kind::CargoLoadingGlobals)?;
    let prices = catalog_v3_consumer::rows(catalog, Kind::ShopCommodityGlobals)?;
    let session = CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    let build = archive.build();
    parsed.with_cargo_loading_globals(CatalogRecordSelection::All, None, |sdk| {
        verify_sdk_rows(&sdk, build, loading)
    })??;
    parsed.with_shop_commodity_globals(CatalogRecordSelection::All, None, |sdk| {
        verify_sdk_rows(&sdk, build, prices)
    })??;
    Ok(())
}

fn verify_sdk_rows<Row: Serialize>(
    sdk: &EquipmentSnapshot<'_, Row>,
    build: Option<&Build>,
    expected: &[Value],
) -> TestResult {
    require_marker_inventory(sdk.source_inventory())?;
    let coverage = sdk.coverage();
    if sdk.build() != build
        || !matches!(sdk.availability(), DatasetAvailability::Available)
        || !coverage.unreadable_headers.is_empty()
        || !coverage.unreadable_bodies.is_empty()
        || !coverage.incomplete_fields.is_empty()
        || coverage.skipped_leftovers != 0
        || sdk.rows().len() != expected.len()
    {
        return Err(
            "the selective cargo query differs in Build or complete physical coverage".into(),
        );
    }
    compare_marker_rows(sdk.rows().iter().map(wire_row), expected)
}

fn compare_marker_rows(
    mut observed: impl Iterator<Item = TestResult<Value>>,
    expected: &[Value],
) -> TestResult {
    let mut identities = HashSet::new();
    for original in expected {
        let owner = record_index(original)?;
        if !identities.insert(owner) {
            return Err("a canonical cargo Record occurs more than once".into());
        }
        let sdk = observed
            .next()
            .transpose()?
            .ok_or("the selective cargo query omitted a canonical physical owner")?;
        if record_index(&sdk)? != owner {
            return Err(
                "selective cargo row has a different physical owner or canonical position".into(),
            );
        }
        let mut expected = original.clone();
        project_full_value(&mut expected)?;
        if let Some(path) = first_difference(&expected, &sdk) {
            return Err(format!("the selective cargo row differs at {path}").into());
        }
    }
    if observed.next().is_some() {
        return Err("the selective cargo query added a physical owner".into());
    }
    Ok(())
}
fn record_index(row: &Value) -> TestResult<u64> {
    row.pointer("/recordIndex/value")
        .and_then(Value::as_u64)
        .ok_or_else(|| "a cargo row needs a physical Record position".into())
}

#[test]
fn cargo_global_marker_projection_preserves_physical_order_and_encryption() -> TestResult {
    use serde_json::json;

    let full = [
        full_cargo_price(9, 15, true),
        full_cargo_price(4, 20, false),
    ];
    let markers = [
        json!({
            "recordIndex": {"state": "present", "value": 9, "containsEncryptedSource": true},
            "autoLoadingBasePrice": {"state": "present", "value": 15, "containsEncryptedSource": true}
        }),
        json!({
            "recordIndex": {"state": "present", "value": 4, "containsEncryptedSource": false},
            "autoLoadingBasePrice": {"state": "present", "value": 20, "containsEncryptedSource": false}
        }),
    ];
    compare_marker_rows(markers.iter().cloned().map(Ok), &full)?;

    for (selector, replacement) in [
        ("/autoLoadingBasePrice/value", json!(16)),
        (
            "/autoLoadingBasePrice/containsEncryptedSource",
            json!(false),
        ),
        ("/recordIndex/value", json!(8)),
    ] {
        let [first, second] = &markers;
        let mut changed = first.clone();
        *changed
            .pointer_mut(selector)
            .ok_or("fixture cargo marker")? = replacement;
        assert!(
            compare_marker_rows([changed, second.clone()].into_iter().map(Ok), &full).is_err(),
            "a changed or misattributed cargo marker is rejected at {selector}"
        );
    }

    assert!(
        compare_marker_rows(markers.iter().rev().cloned().map(Ok), &full).is_err(),
        "the physical sequence is checked as well as payloads"
    );
    assert!(
        compare_marker_rows(markers.iter().take(1).cloned().map(Ok), &full).is_err(),
        "omitting a physical owner fails the parity check"
    );
    assert!(
        compare_marker_rows(markers.iter().chain(&markers).cloned().map(Ok), &full).is_err(),
        "appending another owner also fails the parity check"
    );
    assert!(
        compare_marker_rows(full.iter().cloned().map(Ok), &full).is_err(),
        "the SDK payload cannot retain detailed provenance"
    );
    Ok(())
}

fn full_cargo_price(index: u64, price: i32, encrypted: bool) -> Value {
    serde_json::json!({
        "recordIndex": {
            "state": "present", "value": index, "containsEncryptedSource": encrypted,
            "sourceSetComplete": true, "sourceUsesRefs": [format!("record-{index}")]
        },
        "autoLoadingBasePrice": {
            "state": "present", "value": price, "containsEncryptedSource": encrypted,
            "sourceSetComplete": true, "sourceUsesRefs": [format!("price-{index}")]
        }
    })
}
