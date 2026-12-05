// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_export::Kind;
use p4kx_export::catalog_queries::equipment::EquipmentSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, Build, DataForgeEntry};
use serde::Serialize;
use serde_json::Value;

use super::TestResult;
use crate::catalog_v3_consumer;
use crate::real_archive_catalog_table_parity::{first_difference, project_full_value, wire_row};
use crate::real_archive_resource_supply_sdk::claim::{self, Claim};

#[path = "real_archive_cargo_globals_complete_catalog.rs"]
pub(crate) mod complete_catalog;

pub(super) fn verify(
    archive: &Archive,
    entry: &DataForgeEntry,
    catalog: &Value,
) -> TestResult<[Claim; 2]> {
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
    let [loading_path, price_path] = complete_catalog::TABLE_PATHS;
    Ok([
        query(&parsed, build, loading_path, Some(loading))?,
        query(&parsed, build, price_path, Some(prices))?,
    ])
}

#[test]
#[ignore = "standalone SDK peak: configure one cargo global dataset and its verified marker claim"]
fn installed_cargo_global_cold_query() -> TestResult {
    claim::cold(cold_query)
}

fn cold_query(archive: &Archive, dataset: &str) -> TestResult<Claim> {
    let session =
        CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
    query(&session.parsed(None)?, archive.build(), dataset, None)
}

fn query(
    parsed: &ParsedCatalogQueries<'_>,
    build: Option<&Build>,
    dataset: &str,
    expected: Option<&[Value]>,
) -> TestResult<Claim> {
    let [loading, prices] = complete_catalog::TABLE_PATHS;
    let all = CatalogRecordSelection::All;
    if dataset == loading {
        parsed.with_cargo_loading_globals(all, None, |sdk| {
            verify_sdk_rows(&sdk, build, dataset, expected)
        })?
    } else if dataset == prices {
        parsed.with_shop_commodity_globals(all, None, |sdk| {
            verify_sdk_rows(&sdk, build, dataset, expected)
        })?
    } else {
        Err("configure one exact cargo global dataset".into())
    }
}

fn verify_sdk_rows<Row: Serialize>(
    sdk: &EquipmentSnapshot<'_, Row>,
    build: Option<&Build>,
    dataset: &str,
    expected: Option<&[Value]>,
) -> TestResult<Claim> {
    if sdk.coverage().skipped_leftovers != 0 {
        return Err("the cargo query must cover every physical owner".into());
    }
    let claim = Claim::observe(dataset, build, sdk)?;
    if let Some(expected) = expected {
        compare_marker_rows(sdk.rows().iter().map(wire_row), expected)?;
    }
    Ok(claim)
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
fn supply_marker_claim_matches_each_cargo_global_against_full() -> TestResult {
    use std::time::UNIX_EPOCH;

    use p4kx_export::{CatalogOptions, CatalogPublicationMode, build_catalog};
    use p4kx_testkit::{DataForgeBuilder, TestRecord, TestStruct, TestType, TestValue};

    let loading = "autoLoadingBaseLoadingTime";
    let price = "autoLoadingBasePrice";
    let database = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new(super::CARGO).field(loading, TestType::Single))
        .structure(TestStruct::new(super::SHOP).field(price, TestType::Int32))
        .record(
            TestRecord::new(
                1,
                super::CARGO,
                "GlobalCargoLoadingParams.fixture",
                "fixture/loading.xml",
            )
            .value(loading, TestValue::Single(-0.0)),
        )
        .record(
            TestRecord::new(
                2,
                super::SHOP,
                "GlobalShopCommodityParams.fixture",
                "fixture/prices.xml",
            )
            .value(price, TestValue::Int32(42)),
        );
    let (_directory, archive) = claim::fixture(&database)?;
    let options = CatalogOptions {
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..CatalogOptions::new(UNIX_EPOCH)
    };
    let catalog = build_catalog(&archive, options.with_full_provenance())?;
    let full = serde_json::from_slice(catalog.json())?;
    let claims = verify(&archive, &DataForgeEntry::read(&archive)?, &full)?;
    for (dataset, expected) in complete_catalog::TABLE_PATHS.into_iter().zip(claims) {
        assert_eq!(cold_query(&archive, dataset)?, expected, "{dataset}");
    }
    assert!(
        cold_query(&archive, "cargoLoadingGlobals").is_err(),
        "the dataset needs its exact path"
    );
    Ok(())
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
