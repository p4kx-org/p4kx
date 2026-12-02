// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::Kind;
use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_extraction::Archive;

use super::{TestResult, record_index};
use crate::catalog_v3_consumer;
use crate::real_archive_catalog_table_parity::{Origins, Table, capture_rows, verify_tables};
use crate::real_archive_verification::print_line;

pub(crate) const TABLE_PATHS: [&str; 2] = [
    "/configurations/cargoLoadingGlobals",
    "/configurations/shopCommodityGlobals",
];

#[test]
#[ignore = "same Build: set P4KX_DATA_P4K and P4KX_CATALOG_MEASUREMENT_DIR"]
fn installed_cargo_sdk_matches_the_same_complete_catalog() -> TestResult {
    let counts = verify_tables(TABLE_PATHS, read_sdk)?;
    let [loading, prices] = counts.rows;
    print_line(&format!(
        "cargo SDK parity: loadingRows={loading} shopRows={prices} sourceUses={} physicalSources={}",
        counts.source_uses, counts.physical_sources,
    ));
    Ok(())
}

/// Verifies the public queries and captures their scoped Full producer tables.
pub(crate) fn read_sdk(archive: &Archive, origins: &mut Origins) -> TestResult<[Table; 2]> {
    let (catalog, summary) = super::super::verify_archive(archive)?;
    let mut capture = |kind| {
        let rows = catalog_v3_consumer::rows(&catalog, kind)?;
        capture_rows(
            DatasetAvailability::Available,
            rows,
            summary.source_inventory(),
            origins,
            record_index,
        )
    };
    Ok([
        capture(Kind::CargoLoadingGlobals)?,
        capture(Kind::ShopCommodityGlobals)?,
    ])
}
