// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};

const OWNER: u128 = 0x8101;
const CONTRACT: u128 = 0x8102;
const LOCALITY: u128 = 0x8103;
const UNUSED: u128 = 0x8104;
const NORTH: u128 = 0x8105;
const SOUTH: u128 = 0x8106;
const DANGLING: u128 = 0x8107;
const LOCATION_FIELD: &str = "availableLocations";
const LOCALITY_TYPE: &str = "MissionLocality";

#[derive(Clone, Copy)]
pub(super) enum Case {
    Ordered,
    AbsentField,
    MissingLocality,
}

pub(super) fn database(case: Case) -> Vec<u8> {
    let source = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("ContractGenerator").array("generators", pointer("Handler")))
        .structure(TestStruct::new("Handler").array("contracts", pointer("Contract")))
        .structure(
            TestStruct::new("Contract")
                .field("id", TestType::Guid)
                .field("debugName", TestType::String)
                .array("additionalPrerequisites", pointer("ContractPrerequisite")),
        )
        .structure(TestStruct::new("ContractPrerequisite"))
        .structure(
            TestStruct::new("ContractPrerequisite_Locality")
                .parent("ContractPrerequisite")
                .field("localityAvailable", TestType::Reference),
        )
        .structure(TestStruct::new("StarMapObject").field("name", TestType::Locale))
        .record(generator());
    let schema = TestStruct::new(LOCALITY_TYPE);
    let selected = locality(LOCALITY, "Selected");
    match case {
        Case::Ordered => source
            .structure(schema.array(LOCATION_FIELD, TestType::Reference))
            .record(selected.value(
                LOCATION_FIELD,
                TestValue::Array(vec![
                    TestValue::Reference(SOUTH),
                    TestValue::Null,
                    TestValue::Reference(NORTH),
                    TestValue::Reference(SOUTH),
                    TestValue::Reference(DANGLING),
                ]),
            ))
            .record(locality(LOCALITY, "Shadow"))
            .record(locality(UNUSED, "Unused"))
            .record(object(NORTH, "North", "@north"))
            .record(object(SOUTH, "South", "@south"))
            .build(),
        Case::AbsentField => source.structure(schema).record(selected).build(),
        Case::MissingLocality => source
            .structure(schema)
            .record(locality(UNUSED, "Unused"))
            .build(),
    }
}

fn pointer(name: &str) -> TestType {
    TestType::StrongPointer(name.to_owned())
}

fn generator() -> TestRecord {
    let prerequisite = TestInstance::new("ContractPrerequisite_Locality")
        .value("localityAvailable", TestValue::Reference(LOCALITY));
    let contract = TestInstance::new("Contract")
        .value("id", TestValue::Guid(CONTRACT))
        .value("debugName", TestValue::text("Delivery"))
        .value(
            "additionalPrerequisites",
            TestValue::Array(vec![TestValue::Struct(prerequisite)]),
        );
    let handler = TestInstance::new("Handler").value(
        "contracts",
        TestValue::Array(vec![TestValue::Struct(contract)]),
    );
    TestRecord::new(
        OWNER,
        "ContractGenerator",
        "ContractGenerator.Carrier",
        "libs/foundry/records/contracts/contractgenerator/carrier.xml",
    )
    .value(
        "generators",
        TestValue::Array(vec![TestValue::Struct(handler)]),
    )
}

fn locality(guid: u128, name: &str) -> TestRecord {
    TestRecord::new(
        guid,
        LOCALITY_TYPE,
        format!("{LOCALITY_TYPE}.{name}"),
        format!("libs/foundry/records/missiondata/pu_missionlocality/{name}.xml"),
    )
}

fn object(guid: u128, name: &str, key: &str) -> TestRecord {
    TestRecord::new(
        guid,
        "StarMapObject",
        format!("StarMapObject.{name}"),
        format!("libs/foundry/records/starmap/pu/{name}.xml"),
    )
    .value("name", TestValue::text(key))
}
