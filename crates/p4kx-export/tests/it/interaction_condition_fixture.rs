// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};

use super::{CONDITION, CONDITION_PRESET, CONDITIONS, FIXTURE_CONDITION, PRESET, strong};

const DISPLAY: &str = "ConditionDisplayParams";
const CURSOR: &str = "BlockedCursorParams";
const PICKUP: &str = "InteractionConditionPickUpMissionItem";
const INVERT: &str = "InteractionConditionNOT";
const DISPLAYABLE: &str = "FixtureDisplayableCondition";

pub(super) fn schema(builder: DataForgeBuilder) -> DataForgeBuilder {
    builder
        .structure(
            TestStruct::new(CONDITIONS)
                .array(
                    "presetList",
                    TestType::ReferenceTo(CONDITION_PRESET.to_owned()),
                )
                .array("conditionParams", strong(CONDITION))
                .array("conditionToHideParams", strong(CONDITION)),
        )
        .structure(TestStruct::new(CONDITION))
        .structure(
            TestStruct::new(CONDITION_PRESET)
                .array("conditions", strong(CONDITION))
                .array("conditionToHideParams", strong(CONDITION)),
        )
        .structure(
            TestStruct::new(FIXTURE_CONDITION)
                .parent(CONDITION)
                .field("fixtureFlag", TestType::Bool),
        )
        .structure(
            TestStruct::new(DISPLAYABLE)
                .parent(CONDITION)
                .field("conditionDisplay", strong(DISPLAY)),
        )
        .structure(TestStruct::new(PICKUP).parent(DISPLAYABLE))
        .structure(
            TestStruct::new(INVERT)
                .parent(DISPLAYABLE)
                .field("condition", strong(CONDITION)),
        )
        .structure(
            TestStruct::new(DISPLAY)
                .field("exclusiveDisplay", TestType::Bool)
                .field("blockedCursor", strong(CURSOR))
                .field("blockedHint", strong("FixtureHint")),
        )
        .structure(TestStruct::new(CURSOR).field("blockedCursor", TestType::String))
        .structure(TestStruct::new("FixtureHint"))
}

pub(super) fn preset() -> TestRecord {
    TestRecord::new(
        PRESET,
        CONDITION_PRESET,
        "FixtureConditionPreset",
        "libs/foundry/records/fixture/interaction_preset.xml",
    )
    .value(
        "conditions",
        TestValue::Array(vec![pickup(), TestValue::Null, pickup()]),
    )
    .value(
        "conditionToHideParams",
        TestValue::Array(vec![TestValue::Struct(
            TestInstance::new(INVERT)
                .value("conditionDisplay", TestValue::Null)
                .value("condition", pickup()),
        )]),
    )
}

fn pickup() -> TestValue {
    let cursor = TestInstance::new(CURSOR).value("blockedCursor", TestValue::text("FixtureCursor"));
    let display = TestInstance::new(DISPLAY)
        .value("exclusiveDisplay", TestValue::Bool(false))
        .value("blockedCursor", TestValue::Struct(cursor))
        .value("blockedHint", TestValue::Null);
    TestValue::Struct(
        TestInstance::new(PICKUP).value("conditionDisplay", TestValue::Struct(display)),
    )
}
