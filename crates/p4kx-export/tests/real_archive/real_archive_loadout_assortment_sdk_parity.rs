// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;
use std::env;

use p4kx_export::catalog_queries::equipment::LoadoutAssortmentSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    ProvenanceMode,
};
use p4kx_extraction::Archive;
use serde_json::Value;

use crate::real_archive_catalog_table_parity::{self, Origins, Table, TestResult};
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification;

const DATASET: &str = "/definitions/loadoutAssortments";
const PRODUCER: &str = "P4KX_LOADOUT_ASSORTMENT_CATALOG_PRODUCER_REVISION";
const MODE: &str = "P4KX_LOADOUT_ASSORTMENT_SDK_PROVENANCE";

enum Evidence<'scope> {
    Parity(&'scope mut Origins),
    Cold,
}

#[test]
#[ignore = "same Build: configure the exact complete Normal Catalog producer"]
fn installed_loadout_assortments_match_one_complete_catalog() -> TestResult {
    let revision = env::var(PRODUCER)?;
    real_archive_catalog_table_parity::with_bound_measurement_from_producer(
        &revision,
        |archive, measurement| {
            let mut origins = Origins::default();
            let table = read(
                archive,
                ProvenanceMode::Full,
                Evidence::Parity(&mut origins),
            )?
            .ok_or("the assortment query did not prepare a parity table")?;
            let counts = measurement.verify_tables([DATASET], &[table], &origins)?;
            real_archive_verification::print_line(&format!(
                "complete loadout assortment SDK parity: rows={} sourceUses={} physicalSources={}",
                counts.rows[0], counts.source_uses, counts.physical_sources,
            ));
            Ok(())
        },
    )
}

#[test]
#[ignore = "installed Archive: configure the exact Build and one provenance profile"]
fn installed_loadout_assortment_cold_query() -> TestResult {
    let mode = match env::var(MODE)?.as_str() {
        "markers-only" => ProvenanceMode::MarkersOnly,
        "full" => ProvenanceMode::Full,
        _ => return Err("expected markers-only or full assortment provenance".into()),
    };
    equipment_input::with_archive(|archive| {
        read(archive, mode, Evidence::Cold)?;
        Ok(())
    })
}

fn read(
    archive: &Archive,
    mode: ProvenanceMode,
    evidence: Evidence<'_>,
) -> TestResult<Option<Table>> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?
        .with_provenance_mode(mode)
        .with_loadout_assortments(CatalogRecordSelection::All, None, |snapshot| {
            require_complete(archive, &snapshot, mode)?;
            let rows = snapshot.rows.len();
            let uses = snapshot.source_inventory.use_count();
            let sources = snapshot.source_inventory.source_count();
            real_archive_verification::print_line(&format!(
                "loadout assortment SDK: dataset={DATASET} mode={mode:?} rows={rows} inventoryUses={uses} inventorySources={sources} skippedLeftovers={}",
                snapshot.coverage.skipped_leftovers,
            ));
            match evidence {
                Evidence::Parity(origins) => real_archive_catalog_table_parity::capture_rows(
                    snapshot.availability,
                    &snapshot.rows,
                    &snapshot.source_inventory,
                    origins,
                    physical_record,
                ).map(Some),
                Evidence::Cold => {
                    verify_physical_rows(&snapshot)?;
                    Ok(None)
                }
            }
        })?
}

fn require_complete(
    archive: &Archive,
    snapshot: &LoadoutAssortmentSnapshot<'_>,
    mode: ProvenanceMode,
) -> TestResult {
    if archive.build().is_none()
        || snapshot.build.as_ref() != archive.build()
        || !matches!(snapshot.availability, DatasetAvailability::Available)
        || snapshot.rows.is_empty()
        || !snapshot.coverage.unreadable_headers.is_empty()
        || !snapshot.coverage.unreadable_bodies.is_empty()
        || !snapshot.coverage.incomplete_fields.is_empty()
        || snapshot.source_inventory.provenance_mode() != mode
    {
        return Err("expected all original assortment rows in the exact installed Build".into());
    }
    if mode == ProvenanceMode::Full
        && (snapshot.source_inventory.use_count() == 0
            || snapshot.source_inventory.source_count() == 0)
    {
        return Err("the Full assortment query lacks original source evidence".into());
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
