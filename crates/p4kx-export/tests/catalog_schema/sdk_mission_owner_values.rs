// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::mission_definitions::owner_visit::{
    MissionOwnerDefinitionRow, MissionOwnerDefinitionSelection,
};
use p4kx_export::catalog_queries::mission_definitions::{
    MissionDefinitionFamily, MissionDefinitionRows, MissionDefinitionSelection,
};
use p4kx_export::catalog_queries::mission_properties::{
    MissionPropertyOwnerFamily, MissionPropertySelection, MissionPropertySource,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, OriginalValueErrorFacts,
    ParsedCatalogQueries,
};
use p4kx_extraction::{CancelToken, EvidenceStatus};
use serde_json::Value;

use super::super::super::record_values;
use super::{BROKER, TEMPLATE, TEMPLATE_GUID, TestResult, fixture};
use crate::sdk_marker_values as markers;

const ALL: CatalogRecordSelection = CatalogRecordSelection::All;
const EXCLUDED_TEMPLATE: u32 = 7;
const FAULTY_BROKER: u32 = 6;

#[test]
fn mission_values_preserve_physical_ties_and_query_specific_admission() -> TestResult {
    let (_folder, archive) = fixture::open_with_skipped_owners(TEMPLATE_GUID)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let duplicate = "00000000-0000-0000-0000-000000000002".parse()?;
    for records in [
        ALL,
        CatalogRecordSelection::Guid(duplicate),
        CatalogRecordSelection::RecordIndex(EXCLUDED_TEMPLATE),
        CatalogRecordSelection::RecordIndex(u32::MAX),
    ] {
        check_properties(&parsed, TEMPLATE, records)?;
        check_definitions(
            &parsed,
            MissionDefinitionSelection::new(MissionDefinitionFamily::ContractTemplates, records),
            MissionOwnerDefinitionSelection::ContractTemplates(records),
        )?;
        check_property_visit(&parsed, records)?;
    }
    check_brokers(&parsed, ALL)
}

#[test]
fn mission_values_preserve_dangling_guids_and_malformed_payloads() -> TestResult {
    for fault in [
        fixture::BrokerFieldFault::MissingTarget,
        fixture::BrokerFieldFault::MalformedFlag,
    ] {
        let (_folder, archive) = fixture::open_with_broker_fault(fault)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let records = CatalogRecordSelection::RecordIndex(FAULTY_BROKER);
        check_brokers(&parsed, records)?;
        check_property_visit(&parsed, records)?;
    }
    Ok(())
}

#[test]
fn condition_cannot_resolve_a_property_from_another_owner() -> TestResult {
    let (_folder, archive) =
        fixture::open_with_broker_fault(fixture::BrokerFieldFault::OutsideOwner)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let records = CatalogRecordSelection::RecordIndex(FAULTY_BROKER);
    let selection = MissionPropertySelection::new(BROKER, records);
    parsed.with_mission_properties(selection, None, |checked| -> TestResult {
        let [source] = checked.sources.as_slice() else {
            return Err("expected the owner of the invalid condition".into());
        };
        let [flow] = checked.flows.as_slice() else {
            return Err("expected the original flow".into());
        };
        assert_eq!(flow.triggers().len(), 1, "original trigger retained");
        assert!(
            flow.referenced_fields().is_empty(),
            "a weak pointer cannot bind the same field on a different local target",
        );
        assert!(
            source.arena.values().iter().any(|value| matches!(
                value.original().original_error(),
                Some(OriginalValueErrorFacts::OutsideRecord { .. })
            )),
            "original weak pointer retains the external target coordinates",
        );
        Ok(())
    })??;
    check_brokers(&parsed, records)?;
    check_property_visit(&parsed, records)
}

fn check_brokers(parsed: &ParsedCatalogQueries<'_>, records: CatalogRecordSelection) -> TestResult {
    check_properties(parsed, BROKER, records)?;
    check_definitions(
        parsed,
        MissionDefinitionSelection::new(MissionDefinitionFamily::MissionBrokerEntries, records),
        MissionOwnerDefinitionSelection::MissionBrokerEntries(records),
    )
}

fn definition_rows(rows: &MissionDefinitionRows<'_>) -> TestResult<Vec<Value>> {
    match rows {
        MissionDefinitionRows::ContractTemplates(rows) => Ok(rows
            .iter()
            .map(serde_json::to_value)
            .collect::<Result<_, _>>()?),
        MissionDefinitionRows::MissionBrokerEntries(rows) => Ok(rows
            .iter()
            .map(serde_json::to_value)
            .collect::<Result<_, _>>()?),
        _ => Err("expected Template or Broker definitions".into()),
    }
}

fn check_definitions(
    parsed: &ParsedCatalogQueries<'_>,
    selection: MissionDefinitionSelection,
    owners: MissionOwnerDefinitionSelection,
) -> TestResult {
    let values = parsed.values_only();
    parsed.with_mission_definitions(selection, None, |checked| -> TestResult {
        let expected = definition_rows(&checked.rows)?;
        values.with_mission_definitions(selection, None, |result| -> TestResult {
            assert!(
                matches!(result.evidence, EvidenceStatus::Unassessed),
                "definition evidence"
            );
            assert_eq!(result.build, checked.build, "Archive build");
            assert!(
                result.available_languages.is_empty(),
                "no locale for raw owners"
            );
            record_values::check_availability(checked.availability, result.availability)?;
            record_values::check_selection(&checked.coverage, &result.selection);
            markers::check(&expected, &definition_rows(&result.rows)?)
        })??;
        let mut visited = Vec::new();
        let summary =
            values.visit_mission_owner_definitions(owners, None, |snapshot| -> TestResult {
                assert!(
                    matches!(snapshot.evidence, EvidenceStatus::Unassessed),
                    "owner evidence"
                );
                visited.push(match &snapshot.row {
                    MissionOwnerDefinitionRow::ContractTemplate(row) => serde_json::to_value(row)?,
                    MissionOwnerDefinitionRow::MissionBrokerEntry(row) => {
                        serde_json::to_value(row)?
                    }
                    _ => return Err("unexpected owner family".into()),
                });
                Ok(())
            })?;
        assert!(
            matches!(summary.evidence, EvidenceStatus::Unassessed),
            "visit evidence"
        );
        assert_eq!(summary.owner_count, expected.len(), "physical owner count");
        assert_eq!(summary.build, checked.build, "Archive build");
        record_values::check_availability(checked.availability, summary.availability)?;
        record_values::check_selection(&checked.coverage, &summary.selection);
        markers::check(&expected, &visited)
    })?
}

fn sources(rows: &[MissionPropertySource<'_>]) -> TestResult<Vec<Value>> {
    Ok(rows
        .iter()
        .map(|source| serde_json::to_value((&source.owner, &source.arena)))
        .collect::<Result<_, _>>()?)
}

fn check_properties(
    parsed: &ParsedCatalogQueries<'_>,
    family: MissionPropertyOwnerFamily,
    records: CatalogRecordSelection,
) -> TestResult {
    let selection = MissionPropertySelection::new(family, records);
    parsed.with_mission_properties(selection, None, |checked| -> TestResult {
        parsed
            .values_only()
            .with_mission_properties(selection, None, |result| -> TestResult {
                assert!(
                    matches!(result.evidence, EvidenceStatus::Unassessed),
                    "property evidence"
                );
                assert_eq!(result.build, checked.build, "Archive build");
                record_values::check_availability(checked.availability, result.availability)?;
                record_values::check_selection(&checked.coverage, &result.selection);
                if checked.sources.is_empty() {
                    assert!(
                        result.rows.is_empty()
                            && result.flows.is_empty()
                            && result.sources.is_empty(),
                        "empty selection"
                    );
                    return Ok(());
                }
                markers::check(
                    &[(&checked.rows, &checked.flows, sources(&checked.sources)?)],
                    &[(&result.rows, &result.flows, sources(&result.sources)?)],
                )
            })?
    })?
}

fn check_property_visit(
    parsed: &ParsedCatalogQueries<'_>,
    records: CatalogRecordSelection,
) -> TestResult {
    let mut expected = Vec::new();
    let checked = parsed.visit_mission_properties(records, None, |owner| -> TestResult {
        expected.push(serde_json::to_value((
            &owner.rows,
            &owner.flows,
            &owner.source.owner,
            &owner.source.arena,
        ))?);
        Ok(())
    })?;
    let mut visited = Vec::new();
    let summary =
        parsed
            .values_only()
            .visit_mission_properties(records, None, |owner| -> TestResult {
                assert!(
                    matches!(owner.evidence, EvidenceStatus::Unassessed),
                    "owner evidence"
                );
                visited.push(serde_json::to_value((
                    &owner.rows,
                    &owner.flows,
                    &owner.source.owner,
                    &owner.source.arena,
                ))?);
                Ok(())
            })?;
    assert!(
        matches!(summary.evidence, EvidenceStatus::Unassessed),
        "visit evidence"
    );
    assert_eq!(summary.build, checked.build, "Archive build");
    assert_eq!(summary.owner_count, checked.owner_count, "physical owners");
    assert_eq!(summary.property_count, checked.property_count, "properties");
    assert_eq!(summary.flow_count, checked.flow_count, "flows");
    record_values::check_availability(checked.availability, summary.availability)?;
    record_values::check_selection(&checked.coverage, &summary.selection);
    markers::check(&expected, &visited)
}

#[test]
fn mission_value_visits_stop_at_consumer_errors_and_cancellation() -> TestResult {
    let (_folder, archive) = fixture::open_with_skipped_owners(TEMPLATE_GUID)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let owners = MissionOwnerDefinitionSelection::ContractTemplates(ALL);
    let cancel = CancelToken::new();
    let mut count = 0;
    let cancelled = values.visit_mission_owner_definitions(
        owners,
        Some(&cancel),
        |_| -> Result<(), CatalogError> {
            count += 1;
            cancel.cancel();
            Ok(())
        },
    );
    assert!(
        matches!(cancelled, Err(CatalogError::Cancelled)),
        "no summary after cancellation"
    );
    assert_eq!(count, 1, "cancel before the second Template");
    let stopped = values.visit_mission_properties(ALL, None, |_| -> TestResult {
        Err("consumer stopped".into())
    });
    assert_eq!(
        stopped.err().map(|error| error.to_string()).as_deref(),
        Some("consumer stopped"),
        "consumer error"
    );
    let stopped = values.visit_mission_owner_definitions(owners, None, |_| -> TestResult {
        Err("consumer stopped".into())
    });
    assert_eq!(
        stopped.err().map(|error| error.to_string()).as_deref(),
        Some("consumer stopped"),
        "owner consumer error"
    );
    let cancelled =
        values.visit_mission_properties(ALL, Some(&cancel), |_| -> Result<(), CatalogError> {
            count += 1;
            Ok(())
        });
    assert!(
        matches!(cancelled, Err(CatalogError::Cancelled)),
        "no summary for a cancelled query"
    );
    assert_eq!(count, 1, "cancel before the first property owner");
    Ok(())
}
