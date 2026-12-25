// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::ExportDiagnosticCode;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogRecordSelection, ContractGeneratorSnapshot,
    with_contract_generators,
};
use p4kx_extraction::SourceValueState;
use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};

use super::TestResult;
use super::scope::{OWNER, PREFIX};

#[test]
fn generator_projection_notes_keep_the_complete_original_source() -> TestResult {
    let (_folder, archive) = crate::commodity_v3_fixture::open(
        &interpretation_failure_database(),
        crate::commodity_v3_fixture::DcbOrigin::Plain,
    )?;
    with_contract_generators(
        &archive,
        CatalogRecordSelection::All,
        CatalogLanguageSelection::Selected(&[]),
        None,
        |snapshot| verify_projection_notes(&snapshot),
    )??;
    Ok(())
}

fn verify_projection_notes(snapshot: &ContractGeneratorSnapshot<'_>) -> TestResult {
    let [row] = snapshot.rows.as_slice() else {
        return Err("one original source".into());
    };
    assert!(
        !row.source().values().is_empty(),
        "the complete source arena survives"
    );
    assert_eq!(
        row.completion_tag_results().len(),
        1,
        "the typed result stays visible"
    );
    let result = row
        .completion_tag_results()
        .first()
        .ok_or("one typed result")?;
    assert_eq!(
        result.split_points_for_party().state(),
        SourceValueState::Unsupported,
        "the typed accessor preserves the unsupported authored declaration"
    );
    assert!(
        row.source().value(result.source()).is_some(),
        "the typed result links to its original occurrence"
    );
    assert_eq!(
        snapshot.coverage.incomplete_fields.len(),
        1,
        "the owner is incomplete"
    );
    let [note] = snapshot.projection_notes.as_slice() else {
        return Err("one typed note".into());
    };
    assert!(
        note.blocks_projection(),
        "the source declaration is unsupported"
    );
    assert_eq!(
        note.code(),
        ExportDiagnosticCode::UnsupportedValue,
        "the canonical diagnostic classification is retained"
    );
    assert!(
        note.field().ends_with("splitPointsForParty"),
        "the exact field is identified"
    );
    verify_projection_failure(snapshot)?;

    Ok(())
}

fn verify_projection_failure(snapshot: &ContractGeneratorSnapshot<'_>) -> TestResult {
    assert_eq!(
        snapshot.projection_failures.len(),
        1,
        "the failed item interpretation is explicit"
    );
    assert!(
        snapshot
            .projection_failures
            .first()
            .ok_or("one typed interpretation failure")?
            .error()
            .to_string()
            .contains("contractParams"),
        "the original interpretation failure stays inspectable"
    );
    Ok(())
}

pub(super) fn interpretation_failure_database() -> DataForgeBuilder {
    completion_result_database(TestType::String, TestValue::text("unsupported"))
}

pub(super) fn malformed_result_database() -> DataForgeBuilder {
    completion_result_database(TestType::Bool, TestValue::Raw(vec![2]))
}

fn completion_result_database(storage: TestType, value: TestValue) -> DataForgeBuilder {
    DataForgeBuilder::new()
        .version(8)
        .structure(
            TestStruct::new("ContractGenerator")
                .array("generators", TestType::StrongPointer("Handler".to_owned()))
                .field(
                    "contractResults",
                    TestType::StrongPointer("ContractResult_CompletionTags".to_owned()),
                ),
        )
        .structure(TestStruct::new("Handler").field("contractParams", TestType::UInt32))
        .structure(
            TestStruct::new("ContractResult_CompletionTags").field("splitPointsForParty", storage),
        )
        .record(
            TestRecord::new(
                OWNER,
                "ContractGenerator",
                "ContractGenerator.Typed",
                format!("{PREFIX}typed.xml"),
            )
            .value(
                "generators",
                TestValue::Array(vec![TestValue::Struct(
                    TestInstance::new("Handler").value("contractParams", TestValue::UInt32(3)),
                )]),
            )
            .value(
                "contractResults",
                TestValue::Struct(
                    TestInstance::new("ContractResult_CompletionTags")
                        .value("splitPointsForParty", value),
                ),
            ),
        )
}
