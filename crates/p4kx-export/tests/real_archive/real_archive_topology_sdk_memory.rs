// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::resource_topology::{
    ResourceTopologyPlacementSnapshot, read_resource_topology_placements,
};
use p4kx_extraction::{Archive, ArchiveWatch};

use super::{TestResult, check_selection, open_archive, receipt};
use crate::real_archive_catalog_table_parity::with_bound_measurement_from_producer;
use crate::real_archive_verification::print_line;

#[test]
#[ignore = "real Archive: configure the private Build-bound topology receipt and P4KX_TOPOLOGY_SAMPLE"]
fn installed_topology_sdk_reads_one_verified_root() -> TestResult {
    let archive = open_archive()?;
    let watch = ArchiveWatch::new(&archive);
    let _verified = verified(&archive)?;
    watch
        .check()
        .map_err(|_| "Archive changed during cold topology verification")?;
    print_line("Scoped topology SDK: a single cold query reproduced its verified sample");
    Ok(())
}

fn verified(archive: &Archive) -> TestResult<(u32, ResourceTopologyPlacementSnapshot)> {
    let sample = receipt::Report::sample(archive)?;
    let result = read_resource_topology_placements(archive, sample.record_index, None)
        .map_err(|_| "scoped topology query failed")?;
    check_selection(archive, sample.record_index, &result)?;
    sample.verify(&result)?;
    Ok((sample.record_index, result))
}

#[test]
#[ignore = "same Build: select one verified topology sample and a complete Full producer"]
fn installed_topology_placements_match_retained_complete_catalog() -> TestResult {
    let producer = std::env::var("P4KX_PLACEMENT_CATALOG_PRODUCER_REVISION")?;
    with_bound_measurement_from_producer(&producer, |archive, measurement| {
        let (root, snapshot) = verified(archive)?;
        measurement.verify_topology_placements(root, &snapshot)
    })
}
