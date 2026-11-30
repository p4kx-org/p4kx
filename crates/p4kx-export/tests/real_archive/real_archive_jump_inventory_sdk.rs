// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;

use p4kx_export::StarmapTraversalBudget;
use p4kx_export::catalog_queries::ProvenanceMode;
use p4kx_export::catalog_queries::starmap::{self, JumpInventorySnapshot};
use p4kx_extraction::Archive;
use serde_json::Value;

use crate::real_archive_catalog_table_parity::{self as parity, Origins, Table, TestResult};
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification;

pub(crate) const ENDPOINTS: &str = "/placements/jumpEndpoints";
pub(crate) const CONNECTIONS: &str = "/projections/jumpConnections";
const CENSUS_PREFIX: &str = "Jump SDK census: ";

#[test]
#[ignore = "same Build: configure the installed Archive and completed Normal Full producer"]
fn installed_jump_inventory_matches_retained_complete_catalog() -> TestResult {
    let revision = env::var("P4KX_JUMP_CATALOG_PRODUCER_REVISION")?;
    parity::with_bound_measurement_from_producer(&revision, |archive, measurement| {
        let RetainedJump {
            tables,
            origins,
            census,
        } = capture_installed(archive)?;
        let counts = measurement.verify_tables([ENDPOINTS, CONNECTIONS], &tables, &origins)?;
        real_archive_verification::print_line(&format!(
            "Jump SDK retained parity: endpoints={} connections={} \
             sourceUses={} physicalSources={}",
            counts.rows[0], counts.rows[1], counts.source_uses, counts.physical_sources,
        ));
        report_census(&census);
        Ok(())
    })
}

pub(crate) struct RetainedJump {
    pub(crate) tables: [Table; 2],
    pub(crate) origins: Origins,
    pub(crate) census: String,
}

pub(crate) fn capture_installed(archive: &Archive) -> TestResult<RetainedJump> {
    let snapshot = starmap::read_jump_inventory_with_provenance_mode(
        archive,
        StarmapTraversalBudget::new(),
        ProvenanceMode::Full,
        None,
    )?;
    let census = describe_scope(archive, &snapshot)?;
    let mut origins = Origins::default();
    let endpoints = parity::capture_rows(
        snapshot.endpoint_availability,
        &snapshot.endpoints,
        &snapshot.source_inventory,
        &mut origins,
        endpoint_identity,
    )?;
    let connections = parity::capture_rows(
        snapshot.connections.availability(),
        snapshot.connections.rows(),
        &snapshot.source_inventory,
        &mut origins,
        |_| -> TestResult<()> {
            Err("the authored Jump connection inventory has no row shape".into())
        },
    )?;
    let (uses, sources) = origins.contributing_counts();
    if !snapshot.endpoints.is_empty() && (uses == 0 || sources == 0) {
        return Err("observed endpoints require contributing Full source evidence".into());
    }
    Ok(RetainedJump {
        tables: [endpoints, connections],
        origins,
        census,
    })
}

pub(crate) fn report_census(census: &str) {
    real_archive_verification::print_line(&format!("{CENSUS_PREFIX}{census}"));
}

#[test]
#[ignore = "standalone cold Jump inventory: set the installed Build and accepted census"]
fn installed_jump_inventory_cold_query() -> TestResult {
    let expected = env::var("P4KX_JUMP_COLD_CENSUS")?;
    equipment_input::with_archive(|archive| {
        let snapshot = starmap::read_jump_inventory(archive, StarmapTraversalBudget::new(), None)?;
        let census = describe_scope(archive, &snapshot)?;
        if census != expected {
            return Err("standalone Jump inventory differs from the accepted Full census".into());
        }
        report_census(&census);
        Ok(())
    })
}

fn endpoint_identity(row: &Value) -> TestResult<String> {
    let route = row
        .pointer("/instanceId/value")
        .and_then(Value::as_object)
        .ok_or("the endpoint must carry its physical system root and Child route")?;
    Ok(serde_json::to_string(route)?)
}

fn describe_scope(archive: &Archive, snapshot: &JumpInventorySnapshot) -> TestResult<String> {
    let build = archive
        .build()
        .ok_or("the installed Archive lacks a Build")?;
    let coverage = &snapshot.coverage;
    if snapshot.build.as_ref() != Some(build) || coverage.systems == 0 {
        return Err("the SDK did not inspect a system root in the nominated Build".into());
    }
    Ok(format!(
        "build={} systems={} endpoints={} connections={} endpointAvailability={:?} \
         connectionAvailability={:?} directoryComplete={} recordClassificationsComplete={} \
         endpointInventoryComplete={} incompletePartnerOccurrences={}",
        build.change_number(),
        coverage.systems,
        snapshot.endpoints.len(),
        snapshot.connections.rows().len(),
        snapshot.endpoint_availability,
        snapshot.connections.availability(),
        coverage.directory_complete,
        coverage.record_classifications_complete,
        coverage.endpoint_inventory_complete,
        coverage.incomplete_partner_occurrences,
    ))
}
