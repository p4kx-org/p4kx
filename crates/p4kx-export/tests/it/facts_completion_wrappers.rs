// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession, ContractKey};
use p4kx_extraction::SourceValueState;
use p4kx_testkit::{TestInstance, TestStruct, TestType, TestValue};
use serde_json::json;

use super::{
    Fixture, GATED, Input, REQUIREMENT, TestResult, catalog_contracts, fixture_with,
    health_origin_fixture, origin, tag_list,
};

const REQUIRED: &str = "requiredCompletedContractTags";

#[test]
fn only_a_single_readable_availability_owner_proves_selection() -> TestResult {
    for duplicate in [false, true] {
        let required = || TestValue::Array(vec![tag_list()]);
        let group = TestInstance::new(REQUIREMENT).value(REQUIRED, required());
        let first = TestInstance::new("WeakIntroAvailability").value(
            "prerequisites",
            TestValue::Array(vec![TestValue::Struct(group)]),
        );
        let mut owners = vec![TestValue::Struct(first)];
        if duplicate {
            owners.push(TestValue::Struct(TestInstance::new(
                "WeakIntroAvailability",
            )));
        }
        let bytes = fixture_with(
            TestStruct::new("WeakIntroHandler").array(
                "defaultAvailability",
                TestType::Class("WeakIntroAvailability".to_owned()),
            ),
            TestValue::Array(owners),
            TestStruct::new(REQUIREMENT)
                .array(REQUIRED, TestType::Class("WeakIntroTags".to_owned())),
            required(),
        );
        let fixture = Fixture::open(&bytes, Input::Encrypted, Vec::new())?;
        let (_, catalog) = fixture.diagnostic()?;
        let row = catalog_contracts::entry(&catalog, &health_origin_fixture::guid(GATED), None)?;
        let complete = origin::cell(row, "completionSelectionComplete", "present")?;
        assert_eq!(complete.get("value"), Some(&json!(!duplicate)));
        assert_eq!(complete.get("containsEncryptedSource"), Some(&json!(true)));
        assert_eq!(complete.get("sourceSetComplete"), Some(&json!(!duplicate)));
        let groups = origin::cell(row, "completionRequirements", "present")?;
        let [handler, contract] = origin::rows(groups, "/value")? else {
            return Err("the first owner and the contract each contribute one group".into());
        };
        let level = origin::cell(handler, "level", "present")?;
        assert_eq!(level.get("value"), Some(&json!("handler")));
        assert_eq!(level.get("sourceSetComplete"), Some(&json!(!duplicate)));
        let slots = origin::cell(contract, REQUIRED, "present")?;
        assert_eq!(slots.get("sourceSetComplete"), Some(&json!(true)));
        assert_eq!(origin::rows(slots, "/value")?.len(), 1);
        origin::closure(&catalog)?;
    }
    Ok(())
}

#[test]
fn malformed_availability_and_unreadable_tag_wrapper_retain_distinct_states() -> TestResult {
    let bytes = fixture_with(
        TestStruct::new("WeakIntroHandler").array("defaultAvailability", TestType::Bool),
        TestValue::Array(vec![TestValue::Bool(false)]),
        TestStruct::new(REQUIREMENT).array(REQUIRED, TestType::Reference),
        TestValue::Array(vec![TestValue::Reference(
            0x8100_0000_0000_4000_8000_0000_0000_0001,
        )]),
    );
    let fixture = Fixture::open(&bytes, Input::Encrypted, Vec::new())?;
    let (_, catalog) = fixture.diagnostic()?;
    let row = catalog_contracts::entry(&catalog, &health_origin_fixture::guid(GATED), None)?;
    let complete = origin::cell(row, "completionSelectionComplete", "present")?;
    assert_eq!(complete.get("value"), Some(&json!(false)));
    assert_eq!(complete.get("sourceSetComplete"), Some(&json!(false)));
    let groups = origin::cell(row, "completionRequirements", "present")?;
    let [contract] = origin::rows(groups, "/value")? else {
        return Err("the contract group stays readable".into());
    };
    let list = origin::cell(contract, REQUIRED, "unreadable")?;
    assert_eq!(list.get("sourceSetComplete"), Some(&json!(false)));
    assert_eq!(list.get("containsEncryptedSource"), Some(&json!(true)));
    let session = CatalogQuerySession::open(
        &fixture.archive,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let key = ContractKey::new(health_origin_fixture::guid(GATED).parse()?, None);
    session.parsed(None)?.values_only().with_contract_summary(
        key,
        None,
        |snapshot| -> TestResult {
            let [row] = snapshot.rows.as_slice() else {
                return Err("one gated contract".into());
            };
            assert_eq!(row.completion_selection_complete.value(), Some(&false));
            let [group] = row
                .completion_requirements
                .value()
                .ok_or("readable groups")?
                .as_slice()
            else {
                return Err("one surviving completion group".into());
            };
            assert_eq!(
                group.required_completed_contract_tags.state(),
                SourceValueState::Unreadable
            );
            Ok(())
        },
    )??;
    origin::closure(&catalog)
}
