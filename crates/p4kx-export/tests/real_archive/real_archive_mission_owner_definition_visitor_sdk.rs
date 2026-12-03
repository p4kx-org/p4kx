// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;

use p4kx_export::catalog_queries::mission_definitions::owner_visit::{
    MissionOwnerDefinitionRow, MissionOwnerDefinitionSelection, MissionOwnerDefinitionSnapshot,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
};
use p4kx_extraction::{
    Archive, DataForgeEntry, DataForgeOrigin, InputScope, PhysicalSourceRef, ProvenanceMode,
    SourceInput, SourceUses,
};
use serde_json::json;

use super::super::DefinitionOrder;
use super::{CENSUS, DATASET, FAMILIES, Family, MissionDisposition, PRODUCER};
use crate::real_archive_catalog_table_parity::{
    DefinitionOwner, StreamedDefinitionDigests, TestResult, require_marker_inventory, wire_row,
    with_bound_measurement_from_producer,
};
use crate::real_archive_marker_sdk_ab::{ProbeMode, Rows, Workload};
use crate::real_archive_mission_configuration_sdk::parse_dispositions;
use crate::real_archive_scoped_equipment_sdk::{component_family_parity, equipment_input};
use crate::real_archive_verification::print_line;

#[path = "real_archive_mission_owner_definition_visitor_tests.rs"]
mod tests;

#[test]
#[ignore = "installed Archive: configure the Build, sealed owner census and one dataset"]
fn installed_mission_owner_definition_visitor_cold_query() -> TestResult {
    let path = env::var(DATASET)?;
    let expected = parse_dispositions(&env::var(CENSUS)?)?;
    let (family, disposition) = FAMILIES
        .into_iter()
        .zip(expected)
        .find(|(family, _)| family.path() == path)
        .ok_or("configure one exact Template or Broker definition path")?;
    equipment_input::with_archive(|archive| cold_visit(archive, family, disposition))
}

#[test]
#[ignore = "installed Archive: fresh MarkersOnly process for Contract Templates"]
fn installed_contract_templates_markers_only_cold_visit() -> TestResult {
    let [templates, _] = parse_dispositions(&env::var(CENSUS)?)?;
    cold_markers_visit(Family::Templates, templates)
}

#[test]
#[ignore = "installed Archive: fresh MarkersOnly process for Mission Broker Entries"]
fn installed_mission_broker_entries_markers_only_cold_visit() -> TestResult {
    let [_, brokers] = parse_dispositions(&env::var(CENSUS)?)?;
    cold_markers_visit(Family::Brokers, brokers)
}

#[test]
#[ignore = "same Build: configure the sealed census and complete Normal Catalog"]
fn installed_mission_owner_definition_visitor_matches_complete_catalog() -> TestResult {
    let producer = env::var(PRODUCER)?;
    let expected = parse_dispositions(&env::var(CENSUS)?)?;
    with_bound_measurement_from_producer(&producer, |archive, measurement| {
        let scratch = tempfile::tempdir()?;
        let mut evidence = StreamedDefinitionDigests::new(
            scratch.path(),
            [DefinitionOwner::Record; FAMILIES.len()],
        );
        for (table, (family, disposition)) in FAMILIES.into_iter().zip(expected).enumerate() {
            evidence.prepare_marker_table(table)?;
            let availability =
                visit_expected_definitions(archive, family, disposition, |snapshot| {
                    let row = match &snapshot.row {
                        MissionOwnerDefinitionRow::ContractTemplate(row) => wire_row(row)?,
                        MissionOwnerDefinitionRow::MissionBrokerEntry(row) => wire_row(row)?,
                        _ => {
                            return Err(
                                "the selected visitor emitted a different definition family".into(),
                            );
                        }
                    };
                    evidence.retain_visited_marker_row(table, row, &snapshot.source_inventory)
                })?;
            evidence.record_availability(table, availability)?;
        }
        let counts = evidence
            .compare_tables_with_retained_origins(measurement, FAMILIES.map(Family::path))?;
        if counts.rows != expected.map(|disposition| disposition.owners) {
            return Err("the retained Catalog differs from the terminal visitor census".into());
        }
        print_line(&format!(
            "complete mission owner definition visitor parity: rows={:?} sourceUses={} physicalSources={}",
            counts.rows, counts.source_uses, counts.physical_sources,
        ));
        Ok(())
    })
}

fn cold_visit(archive: &Archive, family: Family, expected: MissionDisposition) -> TestResult {
    let availability = visit_expected_definitions(archive, family, expected, |_| Ok(()))?;
    let MissionDisposition { owners, skipped } = expected;
    let path = family.path();
    print_line(&format!(
        "Mission owner definition visitor SDK: dataset={path} availability={availability:?} owners={owners} ownerUseObservations=0 maximumOwnerInventoryUses=0 maximumOwnerContributingSources=0 skippedLeftovers={skipped}",
    ));
    Ok(())
}

fn cold_markers_visit(family: Family, expected: MissionDisposition) -> TestResult {
    equipment_input::with_archive(|archive| {
        let mode = ProbeMode::MarkersOnly;
        let mut rows = Rows::new(mode, Workload::Verification)?;
        let availability = visit_expected_definitions(archive, family, expected, |snapshot| {
            rows.observe_inventory(&snapshot.source_inventory)?;
            match &snapshot.row {
                MissionOwnerDefinitionRow::ContractTemplate(row) => rows.observe_row(row),
                MissionOwnerDefinitionRow::MissionBrokerEntry(row) => rows.observe_row(row),
                _ => Err("the selected visitor emitted a different definition family".into()),
            }
        })?;
        let MissionDisposition { owners, skipped } = expected;
        let evidence = rows.finish(&json!({
            "availability": availability,
            "ownerCount": owners,
            "skippedLeftovers": skipped,
        }))?;
        let [values, markers, coverage] = evidence.value_marker_digests();
        let path = family.path();
        print_line(&format!(
            "Mission owner definition visitor SDK (MarkersOnly): dataset={path} availability={availability:?} owners={owners} skippedLeftovers={skipped} valuesSha256={values} markersSha256={markers} coverageSha256={coverage}",
        ));
        Ok(())
    })
}

fn visit_expected_definitions(
    archive: &Archive,
    family: Family,
    expected: MissionDisposition,
    mut inspect: impl FnMut(&MissionOwnerDefinitionSnapshot<'_>) -> TestResult,
) -> TestResult<DatasetAvailability> {
    let input = DataForgeEntry::read(archive)?;
    let source = original_owner_input(&input)?;
    let session = CatalogQuerySession::from_entry(
        archive,
        &input,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let records = CatalogRecordSelection::All;
    let selection = match family {
        Family::Templates => MissionOwnerDefinitionSelection::ContractTemplates(records),
        Family::Brokers => MissionOwnerDefinitionSelection::MissionBrokerEntries(records),
    };
    let mut visited = 0;
    let mut order = DefinitionOrder::default();
    let summary =
        session.visit_mission_owner_definitions(selection, None, |snapshot| -> TestResult {
            observe_owner(snapshot, family, &source, &mut order)?;
            inspect(snapshot)?;
            visited += 1;
            Ok(())
        })?;
    let path = family.path();
    if summary.build.is_none() || summary.build.as_ref() != session.build() {
        return Err(format!("{path}: the visitor returned a different Build").into());
    }
    component_family_parity::require_complete(
        path,
        summary.availability,
        summary.owner_count,
        &summary.coverage,
    )?;
    let disposition = MissionDisposition {
        owners: summary.owner_count,
        skipped: summary.coverage.skipped_leftovers,
    };
    if disposition != expected || visited != summary.owner_count {
        return Err(format!(
            "{path}: expected {expected:?}, observed {disposition:?}, callback owners={visited}"
        )
        .into());
    }
    Ok(summary.availability)
}

fn original_owner_input(entry: &DataForgeEntry) -> TestResult<PhysicalSourceRef> {
    let DataForgeOrigin::Archive(origin) = entry.origin() else {
        return Err("the original DataForge is not an Archive Entry".into());
    };
    let source = SourceUses::with_provenance_mode(ProvenanceMode::MarkersOnly)
        .observe(SourceInput::Archive(origin), InputScope::Payload)?;
    Ok(source.source_ref().clone())
}

fn observe_owner(
    snapshot: &MissionOwnerDefinitionSnapshot<'_>,
    family: Family,
    original: &PhysicalSourceRef,
    order: &mut DefinitionOrder,
) -> TestResult {
    require_marker_inventory(&snapshot.source_inventory)?;
    let (source, header) = match (family, &snapshot.row) {
        (Family::Templates, MissionOwnerDefinitionRow::ContractTemplate(row)) => {
            (row.input_ref(), row.header())
        }
        (Family::Brokers, MissionOwnerDefinitionRow::MissionBrokerEntry(row)) => {
            (row.input_ref(), row.header())
        }
        _ => return Err("the selected visitor emitted a different definition family".into()),
    };
    if source != original {
        return Err("the visited definition does not identify the original DataForge Entry".into());
    }
    order.observe(header)
}
