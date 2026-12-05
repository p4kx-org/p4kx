// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::Kind;
use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_extraction::Archive;

use super::super::VerifiedCargo;
use super::{TestResult, record_index};
use crate::catalog_v3_consumer;
use crate::real_archive_catalog_table_parity::{
    Origins, Table, capture_rows, with_bound_measurement_from_producer,
};
use crate::real_archive_verification::print_line;

pub(crate) const TABLE_PATHS: [&str; 2] = [
    "/configurations/cargoLoadingGlobals",
    "/configurations/shopCommodityGlobals",
];

#[test]
#[ignore = "same Build: set P4KX_DATA_P4K, P4KX_CATALOG_MEASUREMENT_DIR and P4KX_CARGO_CATALOG_PRODUCER_REVISION"]
fn installed_cargo_sdk_matches_the_same_complete_catalog() -> TestResult {
    let producer = std::env::var("P4KX_CARGO_CATALOG_PRODUCER_REVISION")?;
    let (counts, claims) =
        with_bound_measurement_from_producer(&producer, |archive, measurement| {
            let cargo = super::super::verify_archive(archive)?;
            let mut origins = Origins::default();
            let tables = capture(&cargo, &mut origins)?;
            let counts = measurement.verify_tables(TABLE_PATHS, &tables, &origins)?;
            Ok((counts, cargo.claims))
        })?;
    let [loading, prices] = counts.rows;
    print_line(&format!(
        "cargo SDK parity: loadingRows={loading} shopRows={prices} sourceUses={} physicalSources={}",
        counts.source_uses, counts.physical_sources,
    ));
    for claim in claims {
        claim.report();
    }
    Ok(())
}

/// Verifies the public queries and captures their scoped Full producer tables.
pub(crate) fn read_sdk(archive: &Archive, origins: &mut Origins) -> TestResult<[Table; 2]> {
    capture(&super::super::verify_archive(archive)?, origins)
}

fn capture(cargo: &VerifiedCargo, origins: &mut Origins) -> TestResult<[Table; 2]> {
    let mut capture = |kind| {
        let rows = catalog_v3_consumer::rows(&cargo.catalog, kind)?;
        capture_rows(
            DatasetAvailability::Available,
            rows,
            cargo.summary.source_inventory(),
            origins,
            record_index,
        )
    };
    Ok([
        capture(Kind::CargoLoadingGlobals)?,
        capture(Kind::ShopCommodityGlobals)?,
    ])
}
