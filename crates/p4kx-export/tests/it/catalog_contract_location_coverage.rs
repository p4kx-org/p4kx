// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::CatalogRecordCoverage;
use p4kx_export::catalog_queries::contract_locations::{self, ContractLocationBatch};
use p4kx_testkit::{DataForgeBuilder, TestRecord, TestStruct, TestType};

use crate::commodity_v3_fixture::{self, DcbOrigin, TestResult};
use crate::health_origin_assertions::declaration_fixture;
use crate::spawns_fixture;

fn damaged_mission_records() -> TestResult<Vec<u8>> {
    const TEMPLATE: &str = "ContractTemplate";
    const TEMPLATE_PATH: &str = "libs/foundry/records/contracts/contracttemplates/empty.xml";
    const DAMAGED_TYPE: &str = "DamagedMissionCandidate";
    let mut bytes = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new(TEMPLATE).field("debugName", TestType::String))
        .structure(TestStruct::new(DAMAGED_TYPE))
        .record(TestRecord::new(
            spawns_fixture::TEMPLATE,
            DAMAGED_TYPE,
            "PossibleMission",
            "libs/foundry/records/contracts/contracttemplates/possible.xml",
        ))
        .record(TestRecord::new(
            spawns_fixture::BROKER,
            DAMAGED_TYPE,
            "Unrelated",
            "libs/unrelated/foreign.xml",
        ))
        .record(
            TestRecord::new(
                spawns_fixture::ELSEWHERE_TEMPLATE,
                TEMPLATE,
                "ContractTemplate.Broken",
                TEMPLATE_PATH,
            )
            .with_instance_index(u16::MAX),
        )
        .record(TestRecord::new(
            spawns_fixture::LEFTOVER_TEMPLATE,
            TEMPLATE,
            "ContractTemplate.Empty",
            TEMPLATE_PATH,
        ))
        .build();
    declaration_fixture::corrupt_definition_name(&mut bytes, DAMAGED_TYPE)?;
    Ok(bytes)
}

#[test]
fn all_visits_distinguish_uncertain_headers_failed_bodies_and_empty_owners() -> TestResult {
    let (_folder, archive) =
        commodity_v3_fixture::open_bytes(damaged_mission_records()?, DcbOrigin::Encrypted)?;

    for batch in [
        ContractLocationBatch::All,
        ContractLocationBatch::CatalogTemplates,
    ] {
        check_damaged_owners(&archive, batch)?;
    }
    Ok(())
}

fn check_damaged_owners(
    archive: &p4kx_extraction::Archive,
    batch: ContractLocationBatch<'_>,
) -> TestResult {
    let mut header = CatalogRecordCoverage::default();
    header.unreadable_headers.push(0);
    let mut body = CatalogRecordCoverage::default();
    body.unreadable_bodies.push(2);
    let mut expected = [
        (0, false, header),
        (2, true, body),
        (3, true, CatalogRecordCoverage::default()),
    ]
    .into_iter();
    let summary = contract_locations::visit_contract_location_queries(
        archive,
        batch,
        None,
        |row| -> TestResult {
            let (index, admitted, coverage) = expected.next().ok_or("unexpected extra owner")?;
            assert_eq!(row.record_index, index, "skip only the proven foreign path");
            assert_eq!(row.owner_guid.is_some(), admitted, "admission at {index}");
            assert_eq!(row.coverage, coverage, "isolated read coverage at {index}");
            assert!(
                row.failures.is_empty(),
                "no field or tag failures at {index}"
            );
            Ok(())
        },
    )?;
    assert!(
        expected.next().is_none(),
        "continue through the readable owner"
    );
    assert_eq!(summary.owner_count, 3, "count both damaged candidates");
    assert_eq!(summary.row_count, 0, "the readable owner is empty");
    assert_eq!(summary.occurrence_count, 0, "no invented declarations");
    Ok(())
}
