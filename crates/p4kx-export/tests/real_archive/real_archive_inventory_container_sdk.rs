// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;
use std::env;

use p4kx_export::catalog_queries::equipment::InventoryContainerDefinition;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
};
use p4kx_export::{Kind, is_kind_leftover};
use p4kx_extraction::{Archive, DataForge, DataForgeEntry};
use serde_json::{Value, json};

use crate::real_archive_catalog_table_parity::{
    DefinitionOwner, StreamedDefinitionDigests, TestResult, with_bound_measurement_from_producer,
};
use crate::real_archive_marker_sdk_ab::{ProbeMode, Rows, Workload};
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification;

const DATASET: &str = "/definitions/inventoryContainers";
const PRODUCER: &str = "P4KX_INVENTORY_CONTAINER_SDK_PRODUCER_REVISION";
const EXPECTED: &str = "P4KX_INVENTORY_CONTAINER_SDK_EXPECTED";

type Retained<'directory> = StreamedDefinitionDigests<'directory, 1>;

#[test]
#[ignore = "installed Archive: configure the expected Build and completed same-Build Normal Full producer"]
fn installed_inventory_container_definitions_match_one_complete_catalog() -> TestResult {
    let producer = env::var(PRODUCER)?;
    with_bound_measurement_from_producer(&producer, |archive, measurement| {
        let scratch = tempfile::tempdir()?;
        let mut retained = Retained::new(scratch.path(), [DefinitionOwner::Record]);
        let expected = read(archive, ProbeMode::Full, Some(&mut retained))?;
        let counts = retained.compare(measurement, [DATASET])?;
        real_archive_verification::print_line(&format!(
            "complete InventoryContainer SDK parity: rows={:?} sourceUses={} physicalSources={}",
            counts.rows, counts.source_uses, counts.physical_sources,
        ));
        real_archive_verification::print_line(&format!(
            "inventoryContainerMarkerExpected={expected}"
        ));
        Ok(())
    })
}

#[test]
#[ignore = "installed Archive: configure the expected Build and exact retained query receipt"]
fn installed_inventory_container_definitions_marker_cold_query() -> TestResult {
    let expected: Value = serde_json::from_str(&env::var(EXPECTED)?)?;
    equipment_input::with_archive(|archive| {
        let actual = read(archive, ProbeMode::MarkersOnly, None)?;
        if actual != expected {
            return Err(
                "InventoryContainer SDK values, markers or scope differ from the retained witness"
                    .into(),
            );
        }
        real_archive_verification::print_line(&format!(
            "inventoryContainerMarkerVerified={actual}"
        ));
        Ok(())
    })
}

fn read(
    archive: &Archive,
    mode: ProbeMode,
    retain: Option<&mut Retained<'_>>,
) -> TestResult<Value> {
    let build = archive
        .build()
        .ok_or("the installed Archive lacks a Build")?;
    let entry = DataForgeEntry::read(archive)?;
    let forge = entry.open()?;
    let (expected, excluded) = source_records(&forge)?;
    let session = CatalogQuerySession::from_entry(
        archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let session = match mode {
        ProbeMode::Full => session.with_provenance_mode(mode.sdk()),
        ProbeMode::MarkersOnly => session,
    };
    session.with_inventory_containers(CatalogRecordSelection::All, None, |snapshot| {
        let coverage = snapshot.coverage();
        let rows = snapshot.rows();
        let inventory = snapshot.source_inventory();
        if snapshot.build() != Some(build)
            || !matches!(snapshot.availability(), DatasetAvailability::Available)
            || !coverage.unreadable_headers.is_empty()
            || !coverage.unreadable_bodies.is_empty()
            || !coverage.incomplete_fields.is_empty()
            || coverage.skipped_leftovers != excluded
        {
            return Err(
                "InventoryContainer SDK selection is incomplete for the configured Build".into(),
            );
        }
        let mut proof = Rows::new(mode, Workload::Verification)?;
        proof.observe_inventory(inventory)?;
        observe_rows(&mut proof, rows, &expected)?;
        if let Some(retained) = retain {
            retained.retain(0, snapshot.availability(), rows, inventory)?;
        }
        let scope = json!({
            "dataset": DATASET,
            "build": [build.change_number(), build.version(), build.branch(), build.build_id()],
            "availability": snapshot.availability(),
            "rows": rows.len(),
            "skippedLeftovers": excluded,
        });
        let evidence = proof.finish(&scope)?;
        let [values, markers, scope_digest] = evidence.value_marker_digests();
        Ok(json!({
            "scope": scope,
            "valuesSha256": values,
            "triStateSha256": markers,
            "scopeCoverageSha256": scope_digest,
        }))
    })?
}

fn observe_rows(
    proof: &mut Rows,
    rows: &[InventoryContainerDefinition<'_>],
    expected: &BTreeSet<u32>,
) -> TestResult {
    let mut selected = BTreeSet::new();
    for row in rows {
        let index = row
            .source()
            .record_index()
            .value()
            .copied()
            .ok_or("InventoryContainer row lacks its physical Record index")?;
        if !selected.insert(index) {
            return Err("InventoryContainer SDK repeated a physical Record index".into());
        }
        proof.observe_row(row)?;
    }
    if &selected != expected {
        return Err("InventoryContainer SDK membership differs from the original DataForge".into());
    }
    Ok(())
}

fn source_records(forge: &DataForge<'_>) -> TestResult<(BTreeSet<u32>, usize)> {
    let kind = Kind::InventoryContainers;
    let rule = kind
        .rule()
        .ok_or("missing InventoryContainer selection rule")?;
    let mut indices = BTreeSet::new();
    let mut excluded = 0;
    for record in forge.records() {
        if record.type_name()? != rule.type_name {
            continue;
        }
        let path = record.record_path()?;
        if rule.matches_path(path) {
            if is_kind_leftover(kind, path, record.name()?) {
                excluded += 1;
            } else {
                indices.insert(record.index());
            }
        }
    }
    if indices.is_empty() {
        return Err("the configured Build has no original InventoryContainer definitions".into());
    }
    Ok((indices, excluded))
}
