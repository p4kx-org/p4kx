// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};

use crate::build::original_input::ship_pool_test_input;
use crate::build::original_input::test_support::TestResult;
use crate::catalog_read::original::OriginalFlowFields;

const PORTS: &str = "SItemPortContainerComponentParams";
const LOADOUT: &str = "SEntityComponentDefaultLoadoutParams";
const DEFAULT_TYPE: u32 = 0;
const MANUAL_TYPE: u32 = 1;

#[test]
fn unreadable_port_defaults_and_nested_loadouts_do_not_certify_an_empty_inventory() -> TestResult {
    let bytes = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("Default").field("entityClass", TestType::Reference))
        .structure(TestStruct::new("Manual").array("entries", TestType::Class("Entry".into())))
        .structure(
            TestStruct::new("Entry").field("loadout", TestType::StrongPointer("Manual".into())),
        )
        .structure(
            TestStruct::new("Port").field("defaultItem", TestType::StrongPointer("Default".into())),
        )
        .structure(TestStruct::new("Component"))
        .structure(
            TestStruct::new(PORTS)
                .parent("Component")
                .array("Ports", TestType::Class("Port".into())),
        )
        .structure(
            TestStruct::new(LOADOUT)
                .parent("Component")
                .field("loadout", TestType::StrongPointer("Manual".into())),
        )
        .structure(
            TestStruct::new("Owner")
                .array("Components", TestType::StrongPointer("Component".into())),
        )
        .record(owner(1, TestValue::Null, TestValue::Null))
        .record(owner(2, unreadable(DEFAULT_TYPE), TestValue::Null))
        .record(owner(3, TestValue::Null, unreadable(MANUAL_TYPE)))
        .build();
    ship_pool_test_input::with_input(&bytes, Vec::new(), |_, _, forge, input| {
        for (index, expected) in [(0, Some(false)), (1, None), (2, None)] {
            let record = forge.record(index).ok_or("synthetic port owner")?;
            let tree = record.tree()?;
            assert_eq!(tree.error_count() == 0, expected.is_some());
            let scope = input.record_scope(&record, &tree)?;
            let fields = OriginalFlowFields::read(&scope, None)?;
            let origin = super::port_inventory(&fields)?;
            assert_eq!(origin.source_set_complete(), expected.is_some());
            assert_eq!(origin.contains_encrypted_source(), expected);
        }
        Ok(())
    })
}

fn unreadable(type_index: u32) -> TestValue {
    TestValue::Raw([type_index.to_le_bytes(), (u32::MAX - 1).to_le_bytes()].concat())
}

fn owner(guid: u128, default_item: TestValue, nested: TestValue) -> TestRecord {
    let port = TestValue::Struct(TestInstance::new("Port").value("defaultItem", default_item));
    let ports = TestInstance::new(PORTS).value("Ports", TestValue::Array(vec![port]));
    let entry = TestValue::Struct(TestInstance::new("Entry").value("loadout", nested));
    let manual = TestInstance::new("Manual").value("entries", TestValue::Array(vec![entry]));
    let loadout = TestInstance::new(LOADOUT).value("loadout", TestValue::Struct(manual));
    TestRecord::new(
        guid,
        "Owner",
        format!("Owner.Test{guid}"),
        format!("test{guid}.xml"),
    )
    .value(
        "Components",
        TestValue::Array(vec![TestValue::Struct(ports), TestValue::Struct(loadout)]),
    )
}
