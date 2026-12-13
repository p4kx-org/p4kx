// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};

#[derive(Clone, Copy, Debug)]
pub(super) enum Case {
    Complete,
    Absent,
    MissingAxis,
    InvalidAxis,
    UnreadableAxis,
    NullPointer,
}

pub(super) fn database(case: Case) -> DataForgeBuilder {
    let mut port = TestStruct::new("SItemPortDef")
        .field("Name", TestType::String)
        .field("MinSize", TestType::UInt32)
        .field("MaxSize", TestType::UInt32);
    if !matches!(case, Case::Absent) {
        let ty = if matches!(case, Case::NullPointer) {
            TestType::StrongPointer("Vec3".to_owned())
        } else {
            TestType::Class("Vec3".to_owned())
        };
        port = port.field("detachDirection", ty);
    }
    let mut slot = TestInstance::new("SItemPortDef").value("Name", TestValue::text("mount"));
    if !matches!(case, Case::Absent) {
        slot = slot.value("detachDirection", direction(case));
    }
    DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("EntityClassDefinition").array(
            "Components",
            TestType::StrongPointer("DataForgeComponentParams".to_owned()),
        ))
        .structure(TestStruct::new("DataForgeComponentParams"))
        .structure(
            TestStruct::new("SItemPortContainerComponentParams")
                .parent("DataForgeComponentParams")
                .array("Ports", TestType::Class("SItemPortDef".to_owned())),
        )
        .structure(port)
        .structure(vector_type(case))
        .record(
            TestRecord::new(
                0x1048,
                "EntityClassDefinition",
                "EntityClassDefinition.DetachDirectionFixture",
                "libs/foundry/records/entities/scitem/fixture/detach_direction.xml",
            )
            .value(
                "Components",
                TestValue::Array(vec![TestValue::Struct(
                    TestInstance::new("SItemPortContainerComponentParams")
                        .value("Ports", TestValue::Array(vec![TestValue::Struct(slot)])),
                )]),
            ),
        )
}

fn vector_type(case: Case) -> TestStruct {
    let vector = TestStruct::new("Vec3")
        .field("x", TestType::Single)
        .field("y", TestType::Single);
    match case {
        Case::MissingAxis => vector,
        Case::InvalidAxis | Case::UnreadableAxis => vector.field("z", TestType::String),
        _ => vector.field("z", TestType::Single),
    }
}

fn direction(case: Case) -> TestValue {
    if matches!(case, Case::NullPointer) {
        return TestValue::Null;
    }
    let vector = TestInstance::new("Vec3")
        .value("x", TestValue::Single(-0.0))
        .value("y", TestValue::Single(f32::from_bits(0x7fc0_1234)));
    let z = match case {
        Case::MissingAxis => return TestValue::Struct(vector),
        Case::InvalidAxis => TestValue::text("invalid axis"),
        Case::UnreadableAxis => TestValue::Raw((u32::MAX - 1).to_le_bytes().to_vec()),
        _ => TestValue::Single(0.75),
    };
    TestValue::Struct(vector.value("z", z))
}
