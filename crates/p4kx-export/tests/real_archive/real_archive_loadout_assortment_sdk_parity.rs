// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;
use std::env;

use p4kx_export::catalog_queries::equipment::LoadoutAssortmentSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
};
use p4kx_extraction::Archive;
use serde_json::Value;

use crate::real_archive_catalog_table_parity::{self, Origins, TestResult};
use crate::real_archive_marker_sequence::{self as markers, MarkerSequence, RecordClaim};
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification;

const DATASET: &str = "/definitions/loadoutAssortments";
const PRODUCER: &str = "P4KX_LOADOUT_ASSORTMENT_CATALOG_PRODUCER_REVISION";

#[test]
#[ignore = "same Build: configure the exact complete Normal Catalog producer"]
fn installed_loadout_assortments_match_one_complete_catalog() -> TestResult {
    let revision = env::var(PRODUCER)?;
    let claim = real_archive_catalog_table_parity::with_bound_measurement_from_producer(
        &revision,
        |archive, measurement| {
            let mut origins = Origins::default();
            let (table, claim) = read(archive, |snapshot| {
                let table = real_archive_catalog_table_parity::capture_rows(
                    snapshot.availability,
                    &snapshot.rows,
                    &snapshot.source_inventory,
                    &mut origins,
                    physical_record,
                )?;
                Ok((table, marker_claim(snapshot)?))
            })?;
            let counts =
                measurement.verify_tables_with_retained_marker_origins([DATASET], &[table])?;
            real_archive_verification::print_line(&format!(
                "complete loadout assortment SDK parity: rows={} sourceUses={} physicalSources={}",
                counts.rows[0], counts.source_uses, counts.physical_sources,
            ));
            Ok(claim)
        },
    )?;
    claim.report();
    Ok(())
}

#[test]
#[ignore = "installed Archive: verify all assortment marker rows in a separate SDK process"]
fn installed_loadout_assortment_marker_cold_query() -> TestResult {
    markers::cold_records(DATASET, |archive| {
        read(archive, |snapshot| {
            verify_physical_rows(snapshot)?;
            marker_claim(snapshot)
        })
    })
}

fn marker_claim(snapshot: &LoadoutAssortmentSnapshot<'_>) -> TestResult<RecordClaim> {
    RecordClaim::new(
        DATASET,
        snapshot.build.as_ref(),
        snapshot.coverage.skipped_leftovers,
        MarkerSequence::from_rows(&snapshot.rows)?,
    )
}

#[test]
#[ignore = "installed Archive: configure the exact Build"]
fn installed_loadout_assortment_cold_query() -> TestResult {
    equipment_input::with_archive(|archive| read(archive, verify_physical_rows))
}

fn read<T>(
    archive: &Archive,
    inspect: impl FnOnce(&LoadoutAssortmentSnapshot<'_>) -> TestResult<T>,
) -> TestResult<T> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?
        .with_loadout_assortments(CatalogRecordSelection::All, None, |snapshot| {
            require_complete(archive, &snapshot)?;
            let rows = snapshot.rows.len();
            let uses = snapshot.source_inventory.use_count();
            let sources = snapshot.source_inventory.source_count();
            real_archive_verification::print_line(&format!(
                "loadout assortment SDK: dataset={DATASET} rows={rows} inventoryUses={uses} inventorySources={sources} skippedLeftovers={}",
                snapshot.coverage.skipped_leftovers,
            ));
            inspect(&snapshot)
        })?
}

fn require_complete(archive: &Archive, snapshot: &LoadoutAssortmentSnapshot<'_>) -> TestResult {
    real_archive_catalog_table_parity::require_marker_inventory(&snapshot.source_inventory)?;
    if archive.build().is_none()
        || snapshot.build.as_ref() != archive.build()
        || !matches!(snapshot.availability, DatasetAvailability::Available)
        || snapshot.rows.is_empty()
        || !snapshot.coverage.unreadable_headers.is_empty()
        || !snapshot.coverage.unreadable_bodies.is_empty()
        || !snapshot.coverage.incomplete_fields.is_empty()
    {
        return Err("expected all original assortment rows in the exact installed Build".into());
    }
    Ok(())
}

fn verify_physical_rows(snapshot: &LoadoutAssortmentSnapshot<'_>) -> TestResult {
    let mut physical = BTreeSet::new();
    for row in &snapshot.rows {
        let index = row
            .source
            .record_index()
            .value()
            .copied()
            .ok_or("original physical assortment Record index")?;
        if !physical.insert(index) {
            return Err("the cold assortment query repeats a physical Record".into());
        }
    }
    Ok(())
}

fn physical_record(row: &Value) -> TestResult<u32> {
    row.pointer("/recordIndex/value")
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .ok_or_else(|| "expected an exact physical assortment Record identity".into())
}

#[test]
fn assortment_parity_identity_requires_the_canonical_physical_record() -> TestResult {
    use serde_json::json;
    assert_eq!(
        physical_record(&json!({"recordIndex":{"value":7}}))?,
        7,
        "canonical Record index supplies physical row identity"
    );
    for row in [
        json!({"guid":{"value":"synthetic-guid"}}),
        json!({"ownerRecordIndex":{"value":7}}),
        json!({"recordIndex":{"value":u64::from(u32::MAX)+1}}),
    ] {
        assert!(
            physical_record(&row).is_err(),
            "incomplete or incompatible physical key rejected"
        );
    }
    Ok(())
}
