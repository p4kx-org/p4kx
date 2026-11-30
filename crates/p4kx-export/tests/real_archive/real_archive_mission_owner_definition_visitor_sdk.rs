// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;
use std::slice;

use p4kx_export::catalog_queries::mission_definitions::owner_visit::{
    MissionOwnerDefinitionRow, MissionOwnerDefinitionSelection, MissionOwnerDefinitionSnapshot,
};
use p4kx_export::catalog_queries::{
    CanonicalRecordHeader, CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
    DatasetAvailability,
};
use p4kx_extraction::{Archive, SourceInventory};
use serde::Serialize;
use serde_json::{Value, json};

use super::super::DefinitionOrder;
use super::{CENSUS, DATASET, FAMILIES, Family, MissionDisposition, PRODUCER};
use crate::real_archive_catalog_table_parity::{
    DefinitionOwner, Origins, StreamedDefinitionDigests, TestResult, wire_row,
    with_bound_measurement_from_producer,
};
use crate::real_archive_marker_sdk_ab::{ProbeMode, Rows, Workload};
use crate::real_archive_mission_configuration_sdk::parse_dispositions;
use crate::real_archive_scoped_equipment_sdk::{component_family_parity, equipment_input};
use crate::real_archive_verification::print_line;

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
            let (availability, _) =
                visit_definitions(archive, family, disposition, |row, inventory| {
                    evidence.retain_visited_row(table, row, inventory)
                })?;
            evidence.record_availability(table, availability)?;
        }
        let counts = evidence.compare(measurement, FAMILIES.map(Family::path))?;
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
    let (availability, observed) = visit_definitions(archive, family, expected, |_, _| Ok(()))?;
    let MissionDisposition { owners, skipped } = expected;
    let OwnerObservations {
        use_observations,
        largest_owner_inventory,
        largest_owner_contributing_sources,
        ..
    } = observed;
    let path = family.path();
    print_line(&format!(
        "Mission owner definition visitor SDK: dataset={path} availability={availability:?} owners={owners} ownerUseObservations={use_observations} maximumOwnerInventoryUses={largest_owner_inventory} maximumOwnerContributingSources={largest_owner_contributing_sources} skippedLeftovers={skipped}",
    ));
    Ok(())
}

fn cold_markers_visit(family: Family, expected: MissionDisposition) -> TestResult {
    equipment_input::with_archive(|archive| {
        let mode = ProbeMode::MarkersOnly;
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?
                .with_provenance_mode(mode.sdk());
        let mut rows = Rows::new(mode, Workload::Verification)?;
        let mut order = DefinitionOrder::default();
        let availability = visit_expected_definitions(&session, family, expected, |snapshot| {
            rows.observe_inventory(&snapshot.source_inventory)?;
            match (family, &snapshot.row) {
                (Family::Templates, MissionOwnerDefinitionRow::ContractTemplate(row)) => {
                    order.observe(row.header())?;
                    rows.observe_row(row)
                }
                (Family::Brokers, MissionOwnerDefinitionRow::MissionBrokerEntry(row)) => {
                    order.observe(row.header())?;
                    rows.observe_row(row)
                }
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

fn visit_definitions(
    archive: &Archive,
    family: Family,
    expected: MissionDisposition,
    mut inspect: impl FnMut(Value, &SourceInventory) -> TestResult,
) -> TestResult<(DatasetAvailability, OwnerObservations)> {
    let session =
        equipment_input::full_source_session(archive, CatalogLanguageSelection::Selected(&[]))?;
    let mut observed = OwnerObservations::default();
    let availability = visit_expected_definitions(&session, family, expected, |snapshot| {
        let row = observed.record(family, snapshot)?;
        inspect(row, &snapshot.source_inventory)
    })?;
    Ok((availability, observed))
}

fn visit_expected_definitions(
    session: &CatalogQuerySession<'_>,
    family: Family,
    expected: MissionDisposition,
    mut inspect: impl FnMut(&MissionOwnerDefinitionSnapshot<'_>) -> TestResult,
) -> TestResult<DatasetAvailability> {
    let records = CatalogRecordSelection::All;
    let selection = match family {
        Family::Templates => MissionOwnerDefinitionSelection::ContractTemplates(records),
        Family::Brokers => MissionOwnerDefinitionSelection::MissionBrokerEntries(records),
    };
    let mut visited = 0;
    let summary =
        session.visit_mission_owner_definitions(selection, None, |snapshot| -> TestResult {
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

#[derive(Default)]
struct OwnerObservations {
    order: DefinitionOrder,
    use_observations: usize,
    largest_owner_inventory: usize,
    largest_owner_contributing_sources: usize,
}

impl OwnerObservations {
    fn record(
        &mut self,
        family: Family,
        snapshot: &MissionOwnerDefinitionSnapshot<'_>,
    ) -> TestResult<Value> {
        let inventory = &snapshot.source_inventory;
        match (family, &snapshot.row) {
            (Family::Templates, MissionOwnerDefinitionRow::ContractTemplate(row)) => {
                self.record_definition(row, row.header(), inventory)
            }
            (Family::Brokers, MissionOwnerDefinitionRow::MissionBrokerEntry(row)) => {
                self.record_definition(row, row.header(), inventory)
            }
            _ => Err("the selected visitor emitted a different definition family".into()),
        }
    }

    fn record_definition(
        &mut self,
        definition: &impl Serialize,
        header: &CanonicalRecordHeader<'_>,
        inventory: &SourceInventory,
    ) -> TestResult<Value> {
        self.order.observe(header)?;
        let row = wire_row(definition)?;
        let owner_source = row
            .get("inputRef")
            .and_then(Value::as_str)
            .ok_or("the physical source of the owner Record is missing")?;
        if !inventory
            .iter_sources()
            .any(|source| source.id().as_str() == owner_source)
        {
            return Err("the visitor inventory cannot resolve its owner's inputRef".into());
        }
        let mut origins = Origins::default();
        origins.extend(inventory, slice::from_ref(&row))?;
        let (uses, sources) = origins.contributing_counts();
        self.use_observations = self
            .use_observations
            .checked_add(uses)
            .ok_or("source observation count overflow")?;
        self.largest_owner_inventory = self.largest_owner_inventory.max(inventory.use_count());
        self.largest_owner_contributing_sources =
            self.largest_owner_contributing_sources.max(sources);
        Ok(row)
    }
}
