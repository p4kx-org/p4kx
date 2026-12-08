// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::{Duration, UNIX_EPOCH};

use p4kx_export::CatalogOptions;
use p4kx_export::catalog_queries::{self, CatalogLanguageSelection, CatalogRecordSelection};
use p4kx_extraction::Archive;
use serde_json::json;

use super::{TestResult, origins};
use crate::hauling_fixture::{self, NEAR};

#[test]
fn floating_point_scu_values_match_in_catalog_and_summary() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = Archive::open_with_key(
        hauling_fixture::write_volume_archive(dir.path())?,
        Some(p4kx_testkit::test_key()),
    )?;
    let options = CatalogOptions::new(UNIX_EPOCH + Duration::from_secs(1_792_000_000));
    let built = p4kx_export::build_catalog(&archive, options.with_full_provenance())?;
    let catalog = serde_json::from_slice(built.json())?;
    let detailed = super::orders(&catalog, NEAR, None)?;
    let [order] = detailed.as_slice() else {
        return Err("one volume order expected".into());
    };
    let items = super::json_array(order, "/requirements")?;
    let [finite, unlimited] = items else {
        return Err("two volume requirements expected".into());
    };
    for (requirement, field, expected) in [
        (finite, "minScu", 4.125),
        (finite, "maxScu", 13.0),
        (finite, "maxContainerSize", 0.125),
        (unlimited, "minScu", 0.0),
        (unlimited, "maxScu", 0.0),
        (unlimited, "maxContainerSize", -1.0),
    ] {
        assert_eq!(
            super::json_at(requirement, &format!("/options/0/0/{field}"))?,
            &json!(expected),
            "authored SCU value for {field}"
        );
    }
    catalog_queries::with_contract_summaries(
        &archive,
        CatalogRecordSelection::All,
        CatalogLanguageSelection::AllAvailable,
        None,
        |summary| -> TestResult {
            let [row] = summary.rows.as_slice() else {
                return Err("one volume contract expected".into());
            };
            let orders = serde_json::from_value(serde_json::to_value(&row.hauling_orders)?)?;
            assert_eq!(
                origins::values(orders, false, true)?,
                detailed,
                "detailed and compact projections share the SCU values"
            );
            Ok(())
        },
    )?
}
