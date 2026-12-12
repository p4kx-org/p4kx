// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};

pub(super) const OWNER: u128 = 0x1086_2000;
pub(super) const FIRST: u128 = 0x1086_2001;
pub(super) const SECOND: u128 = 0x1086_2002;
pub(super) const MISSING: u128 = 0x1086_20ff;
const COMPONENT_BASE: &str = "DataForgeComponentParams";
const COMPONENT: &str = "EntityComponentMissionBoardUIProvider";
const UNRELATED: &str = "FixtureBoardUnrelatedComponent";
const BOARD_BASE: &str = "MissionBoardType_Base";
const CAREER: &str = "MissionBoardType_Career";
const NOTICE: &str = "MissionBoardType_Notice";
const FUTURE: &str = "FixtureFutureMissionBoardType";
const REPUTATION: &str = "FactionReputation";
const CAPACITY: &str = "visibleContracts";

pub(super) fn database() -> DataForgeBuilder {
    database_at(
        "libs/foundry/records/fixture_board/owner.xml",
        Some([25, 40, 0, 60, 10]),
    )
}

pub(super) fn shared_item_database() -> DataForgeBuilder {
    database_at(
        "libs/foundry/records/entities/scitem/fixture_board/owner.xml",
        None,
    )
}

fn database_at(path: &str, capacities: Option<[i32; 5]>) -> DataForgeBuilder {
    let provider = TestStruct::new(COMPONENT)
        .parent(COMPONENT_BASE)
        .field("boardType", TestType::StrongPointer(BOARD_BASE.to_owned()));
    let provider = if capacities.is_some() {
        provider.field(CAPACITY, TestType::Int32)
    } else {
        provider
    };
    DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new(REPUTATION))
        .structure(TestStruct::new("EntityClassDefinition").array(
            "Components",
            TestType::StrongPointer(COMPONENT_BASE.to_owned()),
        ))
        .structure(TestStruct::new(COMPONENT_BASE))
        .structure(
            TestStruct::new(UNRELATED)
                .parent(COMPONENT_BASE)
                .field(CAPACITY, TestType::Int32),
        )
        .structure(provider)
        .structure(TestStruct::new(BOARD_BASE))
        .structure(
            TestStruct::new(CAREER)
                .parent(BOARD_BASE)
                .field(
                    "guildFactionReputation",
                    TestType::ReferenceTo(REPUTATION.to_owned()),
                )
                .array("factions", TestType::ReferenceTo(REPUTATION.to_owned())),
        )
        .structure(TestStruct::new(NOTICE).parent(BOARD_BASE))
        .structure(
            TestStruct::new(FUTURE)
                .parent(BOARD_BASE)
                .field("futureScore", TestType::Single),
        )
        .record(faction(FIRST, "first"))
        .record(faction(SECOND, "second"))
        .record(owner(path, capacities))
}

fn faction(guid: u128, name: &str) -> TestRecord {
    TestRecord::new(
        guid,
        REPUTATION,
        format!("FactionReputation.Fixture_{name}"),
        format!("libs/foundry/records/factions/factionreputation/board_fixture_{name}.xml"),
    )
}

fn owner(path: &str, capacities: Option<[i32; 5]>) -> TestRecord {
    let career = TestInstance::new(CAREER)
        .value("guildFactionReputation", TestValue::Reference(SECOND))
        .value(
            "factions",
            TestValue::Array(vec![
                TestValue::Reference(FIRST),
                TestValue::Null,
                TestValue::Reference(MISSING),
                TestValue::Reference(FIRST),
            ]),
        );
    let future = TestInstance::new(FUTURE).value(
        "futureScore",
        TestValue::Single(f32::from_bits(0x7fc0_1086)),
    );
    let board_types = [
        TestValue::Struct(career),
        TestValue::Struct(TestInstance::new(NOTICE)),
        TestValue::Struct(future),
        TestValue::Null,
        TestValue::Struct(TestInstance::new(BOARD_BASE)),
    ];
    let capacities = capacities
        .map(|values| values.map(Some))
        .unwrap_or_default();
    let unrelated = TestInstance::new(UNRELATED).value(CAPACITY, TestValue::Int32(999));
    let mut components = vec![TestValue::Struct(unrelated)];
    components.extend(
        board_types
            .into_iter()
            .zip(capacities)
            .map(|(board_type, capacity)| provider(board_type, capacity)),
    );
    components.insert(3, TestValue::Null);
    TestRecord::new(
        OWNER,
        "EntityClassDefinition",
        "EntityClassDefinition.FixtureBoardOwner",
        path,
    )
    .value("Components", TestValue::Array(components))
}

fn provider(board_type: TestValue, capacity: Option<i32>) -> TestValue {
    let provider = TestInstance::new(COMPONENT).value("boardType", board_type);
    let provider = if let Some(capacity) = capacity {
        provider.value(CAPACITY, TestValue::Int32(capacity))
    } else {
        provider
    };
    TestValue::Struct(provider)
}
