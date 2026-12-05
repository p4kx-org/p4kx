// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::Language;
use serde_json::Value;

use super::{canonical, fixture, verify_texts, walk};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::health_origin_assertions as proof;
use crate::sdk_fixture_catalogs::assert_marker_inventory;

#[test]
fn all_item_definitions_keep_order_and_markers_across_owner_groups() -> TestResult {
    let (_folder, archive) = common::open(&fixture::grouped_database(), DcbOrigin::Encrypted)?;
    let catalog = canonical(&archive)?;
    let mut expected = proof::rows(&catalog, fixture::ROWS)?
        .iter()
        .collect::<Vec<_>>();
    expected.sort_by_key(|&row| {
        (
            row.pointer("/guid/value").and_then(Value::as_str),
            row.pointer("/recordIndex/value").and_then(Value::as_u64),
        )
    });
    assert_eq!(
        expected.len(),
        usize::try_from(fixture::GROUPED_ITEM_COUNT)?,
        "the fixture spans several bounded owner groups"
    );
    CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::English, Language::German]),
        None,
    )?
    .with_item_definitions(
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            assert_marker_inventory(snapshot.source_inventory());
            assert_eq!(
                snapshot.rows().len(),
                expected.len(),
                "all readable Item rows"
            );
            for (row, expected) in snapshot.rows().iter().zip(expected) {
                walk::definition(row, snapshot.source_inventory(), expected)?;
            }
            verify_texts(&snapshot, &catalog)
        },
    )??;
    Ok(())
}
