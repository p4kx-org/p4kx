// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_export::StarmapTraversalBudget;
use p4kx_export::catalog_queries::loot::{self, LootContainer, LootDocumentAdmission};
use p4kx_extraction::{Archive, Checksum};
use sha2::{Digest as _, Sha256};

use crate::real_archive_catalog_table_parity::{
    TestResult, require_marker_inventory, update_json_digest, wire_row,
    with_bound_measurement_from_producer,
};
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification::print_line;

#[path = "real_archive_loot_container_key.rs"]
mod exact;

#[test]
#[ignore = "installed Archive: configure the exact Build"]
fn installed_all_loot_containers_cold_query() -> TestResult {
    equipment_input::with_archive(|archive| read_rows(archive).map(|_| ()))
}

#[test]
#[ignore = "same Build: configure a complete Normal Full producer"]
fn installed_all_loot_containers_match_retained_complete_catalog() -> TestResult {
    let producer = std::env::var("P4KX_LOOT_CONTAINER_CATALOG_PRODUCER_REVISION")?;
    with_bound_measurement_from_producer(&producer, |archive, measurement| {
        let rows = read_rows(archive)?;
        let wire_rows = rows.iter().map(wire_row).collect::<TestResult<Vec<_>>>()?;
        let report = measurement.verify_table_scope_with_retained_marker_origins(
            [],
            &[],
            &[("/lootContainers", &wire_rows)],
            None,
        )?;
        if report.source_uses == 0 || report.physical_sources == 0 {
            return Err("missing retained Loot container origins".into());
        }
        print_line(&format!(
            "Retained Loot container rows={} sourceUses={} physicalSources={}",
            rows.len(),
            report.source_uses,
            report.physical_sources
        ));
        match exact::compare(archive, &rows)? {
            Some(claim) => print_line(&format!("lootContainerExpected={claim}")),
            None => print_line("lootContainerNotSelected=no unique physical parent and system"),
        }
        Ok(())
    })
}

fn read_rows(archive: &Archive) -> TestResult<Vec<LootContainer>> {
    let snapshot = loot::read_loot_containers(archive, StarmapTraversalBudget::new(), None)?;
    require_marker_inventory(&snapshot.source_inventory)?;
    let coverage = &snapshot.coverage;
    if archive.build().is_none()
        || snapshot.build.as_ref() != archive.build()
        || coverage.admission != LootDocumentAdmission::Selected
        || !coverage.is_complete()
        || coverage.visited_containers == 0
        || snapshot.rows.is_empty()
    {
        return Err(format!("incomplete Loot container verification, placement={} links={} unreadable={} placementEntries={:?} lootEntries={:?}",coverage.placements_complete,coverage.links_complete,coverage.unreadable_containers,coverage.placement_entries,coverage.loot_entries).into());
    }
    let mut keys = HashSet::new();
    let mut unresolved = 0;
    let mut missing_counts = 0;
    for row in &snapshot.rows {
        let parent = row.starmap_object_guid.value().map(|guid| guid.get());
        let key = (
            row.multi_config_guid
                .value()
                .ok_or("missing Loot config")?
                .get(),
            row.container.value().ok_or("missing Loot container path")?,
            row.system.value().ok_or("missing Loot system")?,
            parent,
        );
        if !keys.insert(key) {
            return Err("duplicate canonical Loot container key".into());
        }
        unresolved += usize::from(parent.is_none());
        missing_counts += usize::from(row.entity_count.value().is_none());
    }
    let mut hash = Sha256::new();
    update_json_digest(&mut hash, &snapshot.rows)?;
    let digest = Checksum::Sha256(hash.finalize().into()).hex();
    print_line(&format!(
        "Loot container SDK visited={} rows={} withoutResolvedParent={unresolved} withoutEntityCount={missing_counts} ambiguousDocuments={} markerSha256={digest}",
        coverage.visited_containers,
        snapshot.rows.len(),
        coverage.ambiguous_documents
    ));
    Ok(snapshot.rows)
}
