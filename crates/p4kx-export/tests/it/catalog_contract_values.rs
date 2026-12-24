// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ContractKey,
    ContractQueryDiagnostic, ContractValues, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, EvidenceMode, EvidenceStatus, SourceValueState};
use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};
use serde::Serialize;
use serde_json::Value;

use super::{TestResult, query_source_fixture};
use crate::commodity_v3_fixture::{self, DcbOrigin};
use crate::contracts_fixture;

fn unassessed(checked: impl Serialize) -> TestResult<Value> {
    let mut expected = serde_json::to_value(checked)?;
    replace_evidence(&mut expected);
    Ok(expected)
}

fn replace_evidence(value: &mut Value) {
    match value {
        Value::Array(values) => values.iter_mut().for_each(replace_evidence),
        Value::Object(object) => {
            if object.remove("containsEncryptedSource").is_some() {
                object.insert("evidence".to_owned(), "unassessed".into());
            }
            if let Some(Value::Object(fields)) = object.get_mut("fieldOrigins") {
                fields.clear();
            }
            object.values_mut().for_each(replace_evidence);
        }
        _ => {}
    }
}

#[test]
fn contract_values_preserve_details_and_all_linked_tables() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = Archive::open_with_key(
        contracts_fixture::write_archive(folder.path())?,
        Some(p4kx_testkit::test_key()),
    )?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    verify_detail_tables(&parsed)?;
    verify_summary_tables(&parsed)
}

fn verify_unassessed(details: &ContractValues<'_>) {
    assert!(
        matches!(details.evidence, EvidenceStatus::Unassessed),
        "snapshot status"
    );
    assert_ne!(details.rows.len(), 0, "the fixture supplies contracts");
    for row in &details.rows {
        let origin = row.base.guid.origin();
        assert_eq!(
            origin.evidence_mode(),
            EvidenceMode::ValuesOnly,
            "nested GUID mode"
        );
        assert_eq!(
            origin.contains_encrypted_source(),
            None,
            "no encryption assertion"
        );
        assert!(!origin.source_set_complete(), "no completeness assertion");
    }
}

fn verify_detail_tables(parsed: &ParsedCatalogQueries<'_>) -> TestResult {
    let all = CatalogRecordSelection::All;
    let expected = parsed.with_contracts(all, None, |details| {
        unassessed((
            details.rows,
            details.mission_titles,
            details.local_generators,
            details.generators,
            details.dependency_generators,
            details.mission_property_sets,
            details.ship_spawns,
            details.npc_spawns,
            details.entity_spawns,
            details.location_queries,
            details.public_names,
            details.game_texts,
        ))
    })??;
    parsed
        .values_only()
        .with_contracts(all, None, |details| -> TestResult {
            verify_unassessed(&details);
            let actual = serde_json::to_value((
                details.rows,
                details.mission_titles,
                details.local_generators,
                details.generators,
                details.dependency_generators,
                details.mission_property_sets,
                details.ship_spawns,
                details.npc_spawns,
                details.entity_spawns,
                details.location_queries,
                details.public_names,
                details.game_texts,
            ))?;
            assert_eq!(actual, expected, "contract details and dependencies");
            Ok(())
        })?
}

fn verify_summary_tables(parsed: &ParsedCatalogQueries<'_>) -> TestResult {
    let all = CatalogRecordSelection::All;
    let expected = parsed.with_contract_summaries(all, None, |summary| {
        unassessed((
            summary.rows,
            summary.local_generators,
            summary.item_rewards,
            summary.location_queries,
            summary.location_sets,
            summary.public_names,
            summary.game_texts,
        ))
    })??;
    parsed
        .values_only()
        .with_contract_summaries(all, None, |summary| -> TestResult {
            assert!(
                matches!(summary.evidence, EvidenceStatus::Unassessed),
                "summary status"
            );
            let actual = serde_json::to_value((
                summary.rows,
                summary.local_generators,
                summary.item_rewards,
                summary.location_queries,
                summary.location_sets,
                summary.public_names,
                summary.game_texts,
            ))?;
            assert_eq!(actual, expected, "summary rows and linked dependencies");
            Ok(())
        })?
}

fn rejected_handler(local: TestValue) -> DataForgeBuilder {
    let contract = TestInstance::new("Contract")
        .value("id", TestValue::Guid(query_source_fixture::SUB))
        .value("debugName", TestValue::text("Fixture"));
    let handler = TestInstance::new("Handler")
        .value("localGeneratorParams", local)
        .value(
            "defaultAvailability",
            TestValue::Struct(TestInstance::new("OtherAvailability")),
        )
        .value(
            "contracts",
            TestValue::Array(vec![TestValue::Struct(contract)]),
        );
    let owner = TestRecord::new(
        query_source_fixture::ROOT,
        "ContractGenerator",
        "ContractGenerator.Fixture",
        "libs/foundry/records/contracts/contractgenerator/fixture.xml",
    )
    .value(
        "generators",
        TestValue::Array(vec![TestValue::Struct(handler)]),
    );
    DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("OtherAvailability").field("value", TestType::Bool))
        .structure(
            TestStruct::new("Contract")
                .field("id", TestType::Guid)
                .field("debugName", TestType::String),
        )
        .structure(
            TestStruct::new("Handler")
                .field("localGeneratorParams", TestType::Bool)
                .field(
                    "defaultAvailability",
                    TestType::Class("OtherAvailability".to_owned()),
                )
                .array("contracts", TestType::StrongPointer("Contract".to_owned())),
        )
        .structure(
            TestStruct::new("ContractGenerator")
                .array("generators", TestType::StrongPointer("Handler".to_owned())),
        )
        .record(owner)
}

fn handler_fields(diagnostics: &[ContractQueryDiagnostic]) -> Vec<String> {
    diagnostics
        .iter()
        .flat_map(ContractQueryDiagnostic::examples)
        .filter(|example| example.record_index == Some(0))
        .filter_map(|example| example.field.map(|field| field.as_str().to_owned()))
        .collect()
}

#[test]
fn contract_values_keep_rejected_handler_states_and_examples() -> TestResult {
    for (local, state) in [
        (TestValue::Bool(false), SourceValueState::Invalid),
        (TestValue::Raw(vec![2]), SourceValueState::Unreadable),
    ] {
        let (_folder, archive) =
            commodity_v3_fixture::open(&rejected_handler(local), DcbOrigin::Plain)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let all = CatalogRecordSelection::All;
        let fields = parsed.with_contract_summaries(all, None, |summary| {
            handler_fields(&summary.coverage.diagnostics)
        })?;
        for field in ["localGeneratorParams", "defaultAvailability"] {
            assert!(
                fields.iter().any(|path| path.ends_with(field)),
                "original {field} failure"
            );
        }
        parsed
            .values_only()
            .with_contract_summaries(all, None, |summary| -> TestResult {
                let [row] = summary.local_generators.as_slice() else {
                    return Err("one local handler".into());
                };
                assert_eq!(
                    row.local_generator_params().state(),
                    state,
                    "malformed storage"
                );
                let availability = row.default_availability();
                assert_eq!(
                    availability.state(),
                    SourceValueState::Unsupported,
                    "wrong target"
                );
                assert_eq!(
                    availability.origin().contains_encrypted_source(),
                    None,
                    "no field origin"
                );
                assert_eq!(
                    handler_fields(&summary.selection.diagnostics),
                    fields,
                    "diagnostic examples"
                );
                Ok(())
            })??;
    }
    Ok(())
}

#[test]
fn contract_values_keep_logical_parent_child_and_missing_lookups_separate() -> TestResult {
    let (_folder, archive) = commodity_v3_fixture::open_bytes(
        query_source_fixture::database(false, false),
        DcbOrigin::Encrypted,
    )?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let parent = query_source_fixture::CONTRACT_TEXT.parse()?;
    let child = commodity_v3_fixture::guid(query_source_fixture::SUB).parse()?;
    let missing = commodity_v3_fixture::guid(u128::MAX).parse()?;
    for sub in [None, Some(child), Some(missing)] {
        let key = ContractKey::new(parent, sub);
        let expected = parsed.with_contract(key, None, |details| {
            unassessed((
                details.rows,
                details.mission_titles,
                details.mission_property_sets,
            ))
        })??;
        values.with_contract(key, None, |details| -> TestResult {
            assert_eq!(details.rows.is_empty(), sub == Some(missing));
            assert_eq!(
                serde_json::to_value((
                    details.rows,
                    details.mission_titles,
                    details.mission_property_sets
                ))?,
                expected
            );
            Ok(())
        })??;
        let actual = values
            .with_contract_summary(key, None, |summary| serde_json::to_value(summary.rows))??;
        parsed.with_contract_summary(key, None, |summary| -> TestResult {
            for row in &summary.rows {
                assert_eq!(row.guid.origin().evidence_mode(), EvidenceMode::Checked);
            }
            assert_eq!(actual, unassessed(summary.rows)?);
            Ok(())
        })??;
    }
    Ok(())
}
