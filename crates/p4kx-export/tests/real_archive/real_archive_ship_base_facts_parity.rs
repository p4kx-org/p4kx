// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;
use std::fs::File;
use std::io::{BufRead, BufReader};

use p4kx_export::catalog_queries::equipment::ShipSourceSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
};
use p4kx_extraction::Archive;
use serde_json::Value;

use crate::real_archive_catalog_table_parity::{TestResult, first_difference, wire_row};
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification;

const DATASET: &str = "/projections/shipBaseFacts";
const COUNT: &str = "/counts/~1projections~1shipBaseFacts~1rows";

#[test]
#[ignore = "installed Archive: configure the matching Normal Catalog row stream and capture receipt"]
fn installed_ship_base_facts_match_every_canonical_marker_row() -> TestResult {
    equipment_input::with_archive(|archive| {
        let receipt: Value = serde_json::from_reader(BufReader::new(File::open(
            env::var_os("P4KX_SHIP_BASE_CAPTURE")
                .ok_or("configure the private same-Build capture receipt")?,
        )?))?;
        let count = verified_count(archive, &receipt)?;
        let file = File::open(
            env::var_os("P4KX_SHIP_BASE_ROWS").ok_or("configure the private ordered row stream")?,
        )?;
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        parsed.with_ship_sources(CatalogRecordSelection::All, None, |snapshot| {
            compare(&snapshot, archive, BufReader::new(file), count)
        })?
    })
}

fn verified_count(archive: &Archive, receipt: &Value) -> TestResult<u64> {
    let build = archive
        .build()
        .ok_or("the original Archive Build is required")?;
    let count = receipt
        .pointer(COUNT)
        .and_then(Value::as_u64)
        .filter(|count| *count > 0)
        .ok_or("the retained Catalog provides no Ship Base Facts")?;
    if receipt
        .pointer("/build/changeNumber")
        .and_then(Value::as_str)
        != Some(build.change_number())
        || receipt.pointer("/build/buildId").and_then(Value::as_str) != Some(build.build_id())
        || receipt.get("dataset").and_then(Value::as_str) != Some(DATASET)
    {
        return Err("the retained Catalog is not the selected Archive Build and dataset".into());
    }
    Ok(count)
}

fn compare(
    snapshot: &ShipSourceSnapshot<'_>,
    archive: &Archive,
    source: impl BufRead,
    count: u64,
) -> TestResult {
    let rows = snapshot.rows();
    if snapshot.build() != archive.build()
        || !matches!(snapshot.availability(), DatasetAvailability::Available)
        || u64::try_from(rows.len())? != count
    {
        return Err(
            "the SDK Build, availability or physical row count differs from the Catalog".into(),
        );
    }
    let mut expected = source.lines();
    for ship in rows {
        let row = ship.base_facts();
        let index = row
            .ship_record_index()
            .value()
            .ok_or("the SDK row has no physical Ship Record index")?;
        let line = expected.next().ok_or("the SDK emitted an extra row")??;
        let reference: Value = serde_json::from_str(&line)?;
        let actual = wire_row(row)?;
        if let Some(path) = first_difference(&reference, &actual) {
            return Err(
                format!("Ship Base Facts differ at physical Record {index}, field {path}").into(),
            );
        }
    }
    if expected.next().transpose()?.is_some() {
        return Err("the Catalog contains more rows than the SDK".into());
    }
    let coverage = snapshot.coverage();
    real_archive_verification::print_line(&format!(
        "Ship Base Facts rows={} unreadableHeaders={} unreadableBodies={} incompleteFields={}",
        rows.len(),
        coverage.unreadable_headers.len(),
        coverage.unreadable_bodies.len(),
        coverage.incomplete_fields.len()
    ));
    Ok(())
}
