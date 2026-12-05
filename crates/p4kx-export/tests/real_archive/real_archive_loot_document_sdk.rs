// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::loot::{
    LootDocumentAdmission, LootDocumentQuery, LootDocumentReachability, LootDocumentSelection,
    LootDocumentSnapshot, LootEntityContainerDocument,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, DatasetAvailability,
};
use p4kx_extraction::Archive;
use serde_json::Value;

use crate::real_archive_catalog_table_parity::{
    BoundMeasurement, LootDocumentDigests, TestResult, require_marker_inventory, wire_row,
    with_bound_measurement,
};
use crate::real_archive_scoped_equipment_sdk::equipment_input::with_archive;
use crate::real_archive_verification::print_line;

#[test]
#[ignore = "same Build: set P4KX_DATA_P4K and P4KX_CATALOG_MEASUREMENT_DIR"]
fn installed_loot_documents_match_the_same_complete_catalog_and_exact_member() -> TestResult {
    with_bound_measurement(verify)
}

#[test]
#[ignore = "installed Archive and expected Build, measure in a fresh process"]
fn installed_loot_documents_cold_all() -> TestResult {
    cold(
        LootDocumentSelection::All,
        LootDocumentReachability::Enumeration,
    )
}

#[test]
#[ignore = "installed Archive, expected Build and two physical Entry indices"]
fn installed_loot_documents_cold_exact() -> TestResult {
    let selection = LootDocumentSelection::Document {
        container_entry_index: std::env::var("P4KX_LOOT_CONTAINER_ENTRY")?.parse()?,
        document_entry_index: std::env::var("P4KX_LOOT_DOCUMENT_ENTRY")?.parse()?,
    };
    cold(selection, LootDocumentReachability::Reached)
}

fn cold(selection: LootDocumentSelection, reach: LootDocumentReachability) -> TestResult {
    with_archive(|archive| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let queries = session.parsed(None)?;
        let snapshot = queries.read_loot_documents(LootDocumentQuery::new(selection), None)?;
        observe(archive, &snapshot, reach)?;
        if snapshot.selection != selection {
            return Err("Loot document selection changed during the query".into());
        }
        if selection == LootDocumentSelection::All {
            require_enumeration(&snapshot)?;
        } else {
            let [row] = snapshot.rows.as_slice() else {
                return Err("expected one Loot document".into());
            };
            if physical_selection(row)? != selection {
                return Err(
                    "the exact Loot query must return the nominated physical member".into(),
                );
            }
        }
        print_line(&format!(
            "Loot document cold query: rows={} visited={}",
            snapshot.rows.len(),
            snapshot.coverage.visited_loot_containers,
        ));
        Ok(())
    })
}

fn require_enumeration(snapshot: &LootDocumentSnapshot) -> TestResult {
    if !snapshot.coverage.placements_complete {
        return Err("complete Loot document parity requires complete placement traversal".into());
    }
    Ok(())
}

fn verify(archive: &Archive, measurement: &BoundMeasurement) -> TestResult {
    let session = CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)
        .map_err(|_| "open the same-Build Loot document SDK session")?;
    let queries = session
        .parsed(None)
        .map_err(|_| "parse the original DataForge for Loot documents")?;
    let all = queries
        .read_loot_documents(LootDocumentQuery::new(LootDocumentSelection::All), None)
        .map_err(|_| "read the all-set Loot document SDK scope")?;
    observe(archive, &all, LootDocumentReachability::Enumeration)?;
    require_enumeration(&all)?;
    let all_visited = all.coverage.visited_loot_containers;
    let sample = Sample::capture(&all)?;
    let rows = LootDocumentDigests::retain(&all)?;
    drop(all);

    let compared = measurement.verify_loot_document_table(&rows)?;
    let [documents] = compared.rows;
    let exact = queries
        .read_loot_documents(LootDocumentQuery::new(sample.selection), None)
        .map_err(|_| "read an exact member from the verified Loot document set")?;
    observe(archive, &exact, LootDocumentReachability::Reached)?;
    sample.verify(&exact)?;
    let LootDocumentSelection::Document {
        container_entry_index,
        document_entry_index,
    } = sample.selection
    else {
        return Err("expected an exact physical Loot document selection".into());
    };
    print_line(&format!(
        "lootDocumentMarkerExpected={container_entry_index},{document_entry_index}"
    ));
    print_line(&format!(
        "complete Loot document SDK parity: documents={documents} sourceUses={} physicalSources={} exactRows={} allVisited={} exactVisited={}",
        compared.source_uses,
        compared.physical_sources,
        exact.rows.len(),
        all_visited,
        exact.coverage.visited_loot_containers,
    ));
    Ok(())
}

fn observe(
    archive: &Archive,
    snapshot: &LootDocumentSnapshot,
    expected_reach: LootDocumentReachability,
) -> TestResult {
    require_marker_inventory(&snapshot.source_inventory)?;
    let coverage = &snapshot.coverage;
    if archive.build().is_none()
        || snapshot.build.as_ref() != archive.build()
        || !matches!(snapshot.availability, DatasetAvailability::Available)
        || snapshot.rows.is_empty()
        || !coverage.directory_complete
        || coverage.admission != LootDocumentAdmission::Selected
        || coverage.reachability != expected_reach
        || !coverage.documents_complete
        || coverage.visited_loot_containers == 0
    {
        return Err("Loot document SDK scope is incomplete or uses a different Build".into());
    }
    Ok(())
}

fn physical_selection(row: &LootEntityContainerDocument) -> TestResult<LootDocumentSelection> {
    Ok(LootDocumentSelection::Document {
        container_entry_index: row
            .containing_container()
            .value()
            .ok_or("sample lacks a physical containing Entry")?
            .entry_index(),
        document_entry_index: row
            .document()
            .value()
            .ok_or("sample lacks a physical nested Entry")?
            .entry_index(),
    })
}

struct Sample {
    selection: LootDocumentSelection,
    row: Value,
}

impl Sample {
    fn capture(all: &LootDocumentSnapshot) -> TestResult<Self> {
        let row = all.rows.first().ok_or("original Loot document sample")?;
        let selection = physical_selection(row)?;
        Ok(Self {
            selection,
            row: wire_row(row)?,
        })
    }

    fn verify(&self, exact: &LootDocumentSnapshot) -> TestResult {
        let [row] = exact.rows.as_slice() else {
            return Err(
                "the exact SDK request must return one original physical Loot document".into(),
            );
        };
        if exact.selection != self.selection || wire_row(row)? != self.row {
            return Err("the exact SDK row or markers differ from the proven All row".into());
        }
        Ok(())
    }
}
