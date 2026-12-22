// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};

const ENTITY: &str = "EntityClassDefinition";
const COMPONENT: &str = "DataForgeComponentParams";
const PORTS: &str = "SItemPortContainerComponentParams";
const SETUP: &str = "ResourceNetworkPowerPoolSetup";
const BASE: &str = "FixturePool";
pub(super) const DYNAMIC: &str = "DynamicPowerPool";
const FIXED: &str = "FixedPowerPool";
const ITEM: &str = "FixturePowerItem";

fn ports(last_type: TestValue) -> TestInstance {
    let dynamic = |kind, count| {
        TestValue::Struct(
            TestInstance::new(DYNAMIC)
                .value("itemType", kind)
                .value("maxItemCount", TestValue::Int32(count)),
        )
    };
    let fixed = TestValue::Struct(
        TestInstance::new(FIXED)
            .value("itemType", TestValue::text("Pump"))
            .value("poolSize", TestValue::Int32(8)),
    );
    let slots = TestValue::Array(vec![
        dynamic(TestValue::text("Fan"), -1),
        TestValue::Null,
        fixed,
        dynamic(last_type, 0),
    ]);
    let setup = TestInstance::new(SETUP)
        .value("maxDefaultDistribution", TestValue::Bool(false))
        .value("itemPools", slots);
    TestInstance::new(PORTS).value("resourceNetworkPowerPools", TestValue::Struct(setup))
}

pub(super) fn database(last_type: TestValue) -> DataForgeBuilder {
    DataForgeBuilder::new()
        .version(8)
        .enumeration(ITEM, ["Fan", "Pump"])
        .structure(
            TestStruct::new(ENTITY)
                .array("Components", TestType::StrongPointer(COMPONENT.to_owned())),
        )
        .structure(TestStruct::new(COMPONENT))
        .structure(TestStruct::new(PORTS).parent(COMPONENT).field(
            "resourceNetworkPowerPools",
            TestType::Class(SETUP.to_owned()),
        ))
        .structure(
            TestStruct::new(SETUP)
                .field("maxDefaultDistribution", TestType::Bool)
                .array("itemPools", TestType::StrongPointer(BASE.to_owned())),
        )
        .structure(TestStruct::new(BASE).field("itemType", TestType::Enum(ITEM.to_owned())))
        .structure(
            TestStruct::new(DYNAMIC)
                .parent(BASE)
                .field("maxItemCount", TestType::Int32),
        )
        .structure(
            TestStruct::new(FIXED)
                .parent(BASE)
                .field("poolSize", TestType::Int32),
        )
        .record(
            TestRecord::new(
                0x500,
                ENTITY,
                "EntityClassDefinition.FixturePower",
                "libs/foundry/records/entities/spaceships/fixture_power.xml",
            )
            .value(
                "Components",
                TestValue::Array(vec![TestValue::Struct(ports(last_type))]),
            ),
        )
}
