// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, with_contract_summaries,
};
use p4kx_extraction::DataForge;
use p4kx_testkit::{TestRecord, TestStruct};
use serde_json::{Value as Json, json};

use super::{
    CONTROL_GENERATOR, FAILED_REWARD, OTHER_CALLER, database_with_failed_template, is_body_attempt,
};
use crate::catalog_contracts;
use crate::commodity_v3_fixture::{self, DcbOrigin};
use crate::health_origin_assertions::{self as origin, declaration_fixture};
use crate::health_origin_fixture::{self, Fixture, Input, TestResult};

const TYPE_NAME: &str = "TemplateWithDamagedType";

fn fixture() -> TestResult<Vec<u8>> {
    let mut bytes = database_with_failed_template()
        .structure(TestStruct::new(TYPE_NAME))
        .record(TestRecord::new(
            FAILED_REWARD,
            TYPE_NAME,
            "TemplateWithDamagedType.Duplicate",
            "libs/foundry/records/contracts/contracttemplates/duplicate.xml",
        ))
        .build();
    declaration_fixture::corrupt_definition_name(&mut bytes, TYPE_NAME)?;
    Ok(bytes)
}

#[test]
fn unreadable_type_keeps_the_template_attempt_and_incomplete_markers() -> TestResult {
    let bytes = fixture()?;
    let forge = DataForge::open(&bytes)?;
    let target = forge
        .records()
        .last()
        .ok_or("duplicate under the Template path")?;
    assert!(
        target.record_path().is_ok() && target.type_name().is_err(),
        "only the type is unreadable"
    );
    let index = target.index();
    for input in [Input::Plain, Input::Encrypted, Input::Standalone] {
        let fixture = Fixture::open(&bytes, input, Vec::new())?;
        let (_, catalog) = fixture.diagnostic()?;
        let row =
            catalog_contracts::entry(&catalog, &health_origin_fixture::guid(OTHER_CALLER), None)?;
        let marker = matches!(input, Input::Encrypted).then_some(true);
        for field in ["canBeShared", "illegal"] {
            let fact = origin::at(row, &format!("/{field}"))?;
            for member in ["value", "layer"] {
                let cell = origin::cell(fact, member, "unreadable")?;
                assert_eq!(
                    cell.get("sourceSetComplete"),
                    Some(&json!(false)),
                    "the unreadable type prevents complete evidence"
                );
                assert_eq!(
                    cell.get("containsEncryptedSource"),
                    Some(&json!(marker)),
                    "the marker must reflect incomplete selection"
                );
                assert!(
                    origin::uses(&catalog, cell)?
                        .iter()
                        .any(|used| header(used, index, "fileName", "selector")),
                    "the readable path selected the template"
                );
            }
        }
        let uses = origin::rows(&catalog, "/provenance/uses")?;
        assert!(
            uses.iter()
                .any(|used| header(used, index, "sourceType", "attempted")),
            "the original type read failed"
        );
        assert!(
            !uses.iter().any(|used| is_body_attempt(used, index)),
            "the unreadable header prevents reading the body"
        );
        origin::closure(&catalog)?;
    }
    Ok(())
}

fn header(used: &Json, index: u32, field: &str, role: &str) -> bool {
    used.get("role").and_then(Json::as_str) == Some(role)
        && used.pointer("/location/namespace").and_then(Json::as_str)
            == Some("dataforgeRecordHeader")
        && used.pointer("/location/indices") == Some(&json!([index.to_string()]))
        && used.pointer("/location/field").and_then(Json::as_str) == Some(field)
}

#[test]
fn summary_marks_a_template_with_unreadable_type() -> TestResult {
    let (_folder, archive) = commodity_v3_fixture::open_bytes(fixture()?, DcbOrigin::Plain)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    session
        .parsed(None)?
        .values_only()
        .with_contract_summaries(
            CatalogRecordSelection::RecordIndex(CONTROL_GENERATOR),
            None,
            |snapshot| -> TestResult {
                let row = snapshot
                    .rows
                    .iter()
                    .find(|row| row.debug_name == Some("OtherFailedRecord"))
                    .ok_or("selected contract")?;
                let share = serde_json::to_value(&row.can_be_shared)?;
                for member in ["value", "layer"] {
                    assert_eq!(
                        share.get(member),
                        Some(&json!({"state":"unreadable","value":null,"evidence":"unassessed"}))
                    );
                }
                Ok(())
            },
        )??;
    with_contract_summaries(
        &archive,
        CatalogRecordSelection::RecordIndex(CONTROL_GENERATOR),
        CatalogLanguageSelection::Selected(&[]),
        None,
        |snapshot| -> TestResult {
            let row = snapshot
                .rows
                .iter()
                .find(|row| row.debug_name == Some("OtherFailedRecord"))
                .ok_or("selected contract")?;
            let share = serde_json::to_value(&row.can_be_shared)?;
            for member in ["value", "layer"] {
                let cell = share.get(member).ok_or("sharing value or layer")?;
                assert_eq!(
                    cell.get("state"),
                    Some(&json!("unreadable")),
                    "a damaged template cannot prove absence"
                );
                assert_eq!(
                    cell.get("containsEncryptedSource"),
                    Some(&Json::Null),
                    "an incomplete plain selection has an unknown marker"
                );
            }
            Ok(())
        },
    )??;
    Ok(())
}
