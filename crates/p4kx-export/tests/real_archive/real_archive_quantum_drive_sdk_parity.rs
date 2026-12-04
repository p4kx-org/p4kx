// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogRecordSelection, DatasetAvailability, ParsedCatalogQueries,
};

use super::component_family_parity::{self, PhysicalComponentFamily, QueryWitness};
use crate::real_archive_catalog_table_parity::TestResult;
use crate::real_archive_ship_systems_sdk;

#[derive(Clone, Copy)]
struct QuantumDrives;

impl PhysicalComponentFamily for QuantumDrives {
    const DOMAIN: &'static str = "Quantum drives";

    fn path(self) -> &'static str {
        real_archive_ship_systems_sdk::QUANTUM_DRIVES
    }

    fn query(
        self,
        parsed: &ParsedCatalogQueries<'_>,
        witness: QueryWitness<'_>,
    ) -> TestResult<DatasetAvailability> {
        parsed.with_quantum_drives(CatalogRecordSelection::All, None, |snapshot| {
            witness.inspect(&snapshot, |row| row.owner())
        })?
    }
}

#[test]
#[ignore = "same Build: configure the installed Archive and exact completed Normal producer"]
fn installed_quantum_drives_match_complete_catalog() -> TestResult {
    component_family_parity::verify_retained(
        [QuantumDrives],
        "P4KX_QUANTUM_DRIVE_CATALOG_PRODUCER_REVISION",
    )
}

#[test]
#[ignore = "installed Archive: configure the expected Build"]
fn installed_quantum_drives_cold_query() -> TestResult {
    component_family_parity::verify_one_cold(QuantumDrives)
}
