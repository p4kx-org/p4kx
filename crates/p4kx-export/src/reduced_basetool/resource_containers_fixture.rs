// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{
    DataForgeBuilder, TestEntity, TestInstance, TestLoadout, TestLoadoutEntry, TestRecord,
    TestStruct, TestType, TestValue,
};

const TANK: &str = "SCItemFuelTankParams";
const CONTAINER: &str = "ResourceContainer";
const BASE: &str = "SBaseCargoUnit";
const RESOURCE: u128 = 0x4321;
const GROUP: u128 = 0x4322;
const DANGLING: u128 = 0x4323;
const OWNER: u128 = 0x4324;

#[derive(Clone, Copy)]
pub(super) enum Layout {
    Full,
    Absent,
    Invalid,
}

fn container_schema(layout: Layout) -> TestStruct {
    let container = TestStruct::new(CONTAINER)
        .parent("DataForgeComponentParams")
        .array(
            "inclusiveResources",
            TestType::ReferenceTo("ResourceType".to_owned()),
        )
        .array(
            "inclusiveGroups",
            TestType::ReferenceTo("ResourceTypeGroup".to_owned()),
        );
    match layout {
        Layout::Full => container.field("capacity", TestType::StrongPointer(BASE.to_owned())),
        Layout::Absent => container,
        Layout::Invalid => container.field("capacity", TestType::Bool),
    }
}

pub(super) fn database(layout: Layout) -> DataForgeBuilder {
    p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .structure(
            TestStruct::new(TANK)
                .parent("DataForgeComponentParams")
                .field("hydrogenMaxFlowMultiplier", TestType::Single),
        )
        .structure(container_schema(layout))
        .structure(TestStruct::new(BASE))
        .structure(
            TestStruct::new("SCentiCargoUnit")
                .parent(BASE)
                .field("centiSCU", TestType::Int32),
        )
        .structure(
            TestStruct::new("SMicroCargoUnit")
                .parent(BASE)
                .field("microSCU", TestType::Int32),
        )
        .structure(
            TestStruct::new("SStandardCargoUnit")
                .parent(BASE)
                .field("standardCargoUnits", TestType::Single),
        )
        .structure(
            TestStruct::new("FixtureCargoUnit")
                .parent(BASE)
                .field("other", TestType::Single),
        )
        .structure(TestStruct::new("ResourceType"))
        .structure(TestStruct::new("ResourceTypeGroup"))
        .record(TestRecord::new(
            RESOURCE,
            "ResourceType",
            "ResourceType.FixtureFuel",
            "libs/foundry/records/resourcetypedatabase/fixture_fuel.xml",
        ))
        .record(TestRecord::new(
            GROUP,
            "ResourceTypeGroup",
            "ResourceTypeGroup.FixtureFuels",
            "libs/foundry/records/resourcetypedatabase/fixture_fuels.xml",
        ))
        .record(tank(layout))
        .record(
            item("FixtureAlias")
                .component(TestValue::Struct(TestInstance::new(CONTAINER)))
                .record(),
        )
        .record(
            TestEntity::new(
                0x4325,
                "FixtureHolder",
                "libs/foundry/records/entities/scitem/fixture/holder.xml",
            )
            .loadout(TestLoadout::Manual(vec![
                TestLoadoutEntry::class("tank", "FixtureTank"),
                TestLoadoutEntry::class("other", "FixtureAlias"),
            ]))
            .record(),
        )
}

fn item(name: &str) -> TestEntity {
    TestEntity::new(
        OWNER,
        name,
        format!("libs/foundry/records/entities/scitem/fixture/{name}.xml"),
    )
    .attach_type("Misc")
}

fn tank(layout: Layout) -> TestRecord {
    let tank = item("FixtureTank").component(TestValue::Struct(TestInstance::new(TANK)));
    let first = TestInstance::new(CONTAINER)
        .value(
            "inclusiveResources",
            TestValue::Array(vec![
                TestValue::Reference(RESOURCE),
                TestValue::Null,
                TestValue::Reference(DANGLING),
            ]),
        )
        .value(
            "inclusiveGroups",
            TestValue::Array(vec![TestValue::Reference(GROUP)]),
        );
    match layout {
        Layout::Absent => tank.component(TestValue::Struct(first)),
        Layout::Invalid => tank.component(TestValue::Struct(
            first.value("capacity", TestValue::Bool(true)),
        )),
        Layout::Full => {
            let centi =
                TestInstance::new("SCentiCargoUnit").value("centiSCU", TestValue::Int32(125));
            tank.component(TestValue::Struct(
                first.value("capacity", TestValue::Struct(centi)),
            ))
            .component(container(
                TestInstance::new("SMicroCargoUnit").value("microSCU", TestValue::Int32(0)),
            ))
            .component(container(
                TestInstance::new("SStandardCargoUnit")
                    .value("standardCargoUnits", TestValue::Single(2.25)),
            ))
            .component(container(TestInstance::new("FixtureCargoUnit")))
            .component(container(TestInstance::new(BASE)))
            .component(TestValue::Struct(
                TestInstance::new(CONTAINER).value("capacity", TestValue::Null),
            ))
        }
    }
    .record()
}

fn container(unit: TestInstance) -> TestValue {
    TestValue::Struct(TestInstance::new(CONTAINER).value("capacity", TestValue::Struct(unit)))
}
