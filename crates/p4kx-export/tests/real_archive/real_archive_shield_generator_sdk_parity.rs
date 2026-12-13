// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogRecordSelection, DatasetAvailability, ParsedCatalogQueries,
};

use super::component_family_parity::{self, PhysicalComponentFamily, QueryWitness};
use crate::real_archive_catalog_table_parity::TestResult;
use crate::real_archive_ship_systems_sdk;

#[derive(Clone, Copy)]
struct ShieldGenerators;

impl PhysicalComponentFamily for ShieldGenerators {
    const DOMAIN: &'static str = "Shield generators";

    fn path(self) -> &'static str {
        real_archive_ship_systems_sdk::SHIELD_GENERATORS
    }

    fn query(
        self,
        parsed: &ParsedCatalogQueries<'_>,
        witness: QueryWitness<'_>,
    ) -> TestResult<DatasetAvailability> {
        parsed.with_shield_generators(CatalogRecordSelection::All, None, |snapshot| {
            witness.inspect(&snapshot, |row| row.owner())
        })?
    }
}

#[test]
#[ignore = "same Build: configure the installed Archive and exact completed Normal producer"]
fn installed_shield_generators_match_complete_catalog() -> TestResult {
    component_family_parity::verify_retained(
        [ShieldGenerators],
        "P4KX_SHIELD_GENERATOR_CATALOG_PRODUCER_REVISION",
    )
}

#[test]
#[ignore = "installed Archive: configure the expected Build"]
fn installed_shield_generators_cold_query() -> TestResult {
    component_family_parity::verify_one_cold(ShieldGenerators)
}
