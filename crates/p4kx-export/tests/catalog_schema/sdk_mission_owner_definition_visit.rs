// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::mission_definitions::owner_visit::{
    MissionOwnerDefinitionRow, MissionOwnerDefinitionSelection, MissionOwnerDefinitionSnapshot,
    visit_mission_owner_definitions, visit_mission_owner_definitions_from,
};
use p4kx_export::catalog_queries::mission_definitions::{
    MissionDefinitionFamily, MissionDefinitionRows, MissionDefinitionSelection,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
    DatasetAvailability, OriginalValueErrorFacts, ParsedCatalogQueries,
};
use p4kx_export::{CatalogError, CatalogOptions};
use p4kx_extraction::{CancelToken, DataForgeEntry};
use serde_json::{Value, json};

use super::super::super::fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};
use super::{Route, TestResult, broker_definitions, fixture, template_definitions};

const ALL: CatalogRecordSelection = CatalogRecordSelection::All;
const DISTINCT_NULL_TEMPLATE_GUID: u128 = 9;
const BROKERS: MissionOwnerDefinitionSelection =
    MissionOwnerDefinitionSelection::MissionBrokerEntries(ALL);

#[test]
fn mission_owner_definition_visit_preserves_normal_rows_and_original_source_joins() -> TestResult {
    let (_folder, archive) = fixture::open_with_skipped_owners(DISTINCT_NULL_TEMPLATE_GUID)?;
    let entry = DataForgeEntry::read(&archive)?;
    let options = CatalogOptions::new(UNIX_EPOCH);
    let normal = FixtureCatalogs::build(&archive, &entry, options)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?;
    read(&session.parsed(None)?, &normal).map(|_| ())
}

pub(super) fn read(
    parsed: &ParsedCatalogQueries<'_>,
    normal: &FixtureCatalogs,
) -> TestResult<[Route; 2]> {
    let templates = check_family(
        parsed,
        normal,
        MissionDefinitionFamily::ContractTemplates,
        MissionOwnerDefinitionSelection::ContractTemplates(ALL),
        template_definitions::DATASET,
    )?;
    let brokers = check_family(
        parsed,
        normal,
        MissionDefinitionFamily::MissionBrokerEntries,
        BROKERS,
        broker_definitions::DATASET,
    )?;
    Ok([templates, brokers])
}

fn check_family(
    parsed: &ParsedCatalogQueries<'_>,
    normal: &FixtureCatalogs,
    family: MissionDefinitionFamily,
    selection: MissionOwnerDefinitionSelection,
    dataset: &'static str,
) -> TestResult<Route> {
    let (original, coverage) = aggregate(parsed, family)?;
    let mut rows = Vec::new();
    let mut route = None;
    let summary =
        parsed.visit_mission_owner_definitions(selection, None, |snapshot| -> TestResult {
            assert!(
                snapshot.fields_complete,
                "the admitted original fields project completely"
            );
            let row = definition_row(snapshot)?;
            assert_marker_inventory(&snapshot.source_inventory);
            normal.assert_row_sources(&format!("{dataset}/rows/{}", rows.len()))?;
            if route.is_none() {
                route = Some(witness_route(&snapshot.row)?);
            }
            rows.push(row);
            Ok(())
        })?;
    assert_eq!(
        original, rows,
        "rows preserve the complete typed SDK definitions"
    );
    assert_eq!(
        normal.markers.pointer(dataset),
        Some(&json!({"availability": summary.availability, "rows": rows})),
        "Normal order, physical indices, source arenas and all joins"
    );
    assert_eq!(
        summary.owner_count,
        rows.len(),
        "all admitted readable owners"
    );
    assert_eq!(
        summary.coverage, coverage,
        "physical read and admission coverage"
    );
    let route = route.ok_or("expected an admitted mission owner definition")?;
    assert_eq!(route.dataset, dataset, "the typed visitor family");
    Ok(route)
}

fn witness_route(row: &MissionOwnerDefinitionRow<'_>) -> TestResult<Route> {
    match row {
        MissionOwnerDefinitionRow::ContractTemplate(row) => Route::queried_rows(
            template_definitions::DATASET,
            std::slice::from_ref(row),
            None,
        ),
        MissionOwnerDefinitionRow::MissionBrokerEntry(row) => {
            Route::queried_rows(broker_definitions::DATASET, std::slice::from_ref(row), None)
        }
        _ => Err("expected a typed original owner definition".into()),
    }
}

fn aggregate(
    parsed: &ParsedCatalogQueries<'_>,
    family: MissionDefinitionFamily,
) -> TestResult<(Vec<Value>, CatalogRecordCoverage)> {
    parsed.with_mission_definitions(
        MissionDefinitionSelection::new(family, ALL),
        None,
        |snapshot| {
            let rows = match snapshot.rows {
                MissionDefinitionRows::ContractTemplates(rows) => rows
                    .iter()
                    .map(serde_json::to_value)
                    .collect::<Result<_, _>>()?,
                MissionDefinitionRows::MissionBrokerEntries(rows) => rows
                    .iter()
                    .map(serde_json::to_value)
                    .collect::<Result<_, _>>()?,
                _ => return Err("expected an owner definition family".into()),
            };
            assert_marker_inventory(&snapshot.source_inventory);
            Ok((rows, snapshot.coverage))
        },
    )?
}

fn definition_row(snapshot: &MissionOwnerDefinitionSnapshot<'_>) -> TestResult<Value> {
    match &snapshot.row {
        MissionOwnerDefinitionRow::ContractTemplate(row) => Ok(serde_json::to_value(row)?),
        MissionOwnerDefinitionRow::MissionBrokerEntry(row) => Ok(serde_json::to_value(row)?),
        _ => Err("expected a typed original owner definition".into()),
    }
}

#[test]
fn mission_owner_definition_visit_preserves_partial_owner_and_propagates_consumer_error()
-> TestResult {
    const FAULT_RECORD: u32 = 6;
    let (_folder, archive) =
        fixture::open_with_broker_fault(fixture::BrokerFieldFault::MalformedFlag)?;
    let entry = DataForgeEntry::read(&archive)?;
    let exact = MissionOwnerDefinitionSelection::MissionBrokerEntries(
        CatalogRecordSelection::RecordIndex(FAULT_RECORD),
    );
    let summary = visit_mission_owner_definitions_from(
        &archive,
        &entry,
        exact,
        None,
        |snapshot| -> TestResult {
            assert!(
                !snapshot.fields_complete,
                "the malformed original field remains incomplete"
            );
            let MissionOwnerDefinitionRow::MissionBrokerEntry(broker) = &snapshot.row else {
                return Err("expected one original Broker definition".into());
            };
            assert_eq!(
                broker.header().record_index().value(),
                Some(&FAULT_RECORD),
                "exact owner"
            );
            assert!(
                broker.source().values().iter().any(|value| matches!(
                    value.original().original_error(),
                    Some(OriginalValueErrorFacts::InvalidBool { byte, .. })
                        if byte.value() == Some(&3)
                )),
                "the owner arena retains the malformed Boolean byte"
            );
            Ok(())
        },
    )?;
    assert_eq!(summary.owner_count, 1, "a partial owner remains observable");
    assert_eq!(
        summary.coverage.incomplete_fields,
        [FAULT_RECORD],
        "the exact fault reaches terminal coverage"
    );

    let stopped = visit_mission_owner_definitions(&archive, exact, None, |_| -> TestResult {
        Err("consumer stopped".into())
    });
    assert_eq!(
        stopped.err().map(|error| error.to_string()).as_deref(),
        Some("consumer stopped"),
        "no successful terminal report after the consumer error"
    );
    Ok(())
}

#[test]
fn mission_owner_definition_visit_withholds_terminal_coverage_on_cancellation() -> TestResult {
    let (_folder, archive) = fixture::open_with_skipped_owners(DISTINCT_NULL_TEMPLATE_GUID)?;
    let selection = MissionOwnerDefinitionSelection::ContractTemplates(ALL);
    let cancel = CancelToken::new();
    let mut visited = 0;
    let result = visit_mission_owner_definitions(
        &archive,
        selection,
        Some(&cancel),
        |_| -> Result<(), CatalogError> {
            visited += 1;
            cancel.cancel();
            Ok(())
        },
    );
    assert_eq!(
        visited, 1,
        "cancellation stops before the next physical owner"
    );
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "the cancelled visit has no terminal coverage"
    );

    let missing = MissionOwnerDefinitionSelection::ContractTemplates(
        CatalogRecordSelection::RecordIndex(u32::MAX),
    );
    let summary = visit_mission_owner_definitions(&archive, missing, None, |_| -> TestResult {
        Err("missing owner must produce no callback".into())
    })?;
    assert_eq!(summary.owner_count, 0, "no physical owner matches");
    assert!(
        matches!(summary.availability, DatasetAvailability::Available),
        "declaration availability is independent of row selection"
    );
    Ok(())
}
