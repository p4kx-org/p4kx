// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{
    self as testkit, DataForgeBuilder, TestGroup, TestInstance, TestLoadout, TestLoadoutEntry,
    TestRecord, TestRequirement, TestStruct, TestValue,
};

#[derive(Clone, Copy)]
pub(super) enum Case {
    Complete,
    UndeclaredFields,
    UnreadableNested,
    InvalidSlots,
    WrongGroupStorage,
}

pub(super) fn database(case: Case) -> DataForgeBuilder {
    let builder = DataForgeBuilder::new().version(8);
    if matches!(case, Case::UndeclaredFields) {
        return builder
            .structure(TestStruct::new("SLoadoutAssortment"))
            .record(header());
    }
    if matches!(case, Case::WrongGroupStorage) {
        return wrong_group_storage(builder);
    }
    let builder = testkit::entity_schema(builder).structure(TestStruct::new("FixtureOther"));
    let record = match case {
        Case::Complete => complete(),
        Case::UnreadableNested => testkit::assortment_record(
            0x1048,
            "FixtureAssortment",
            &[("Body", vec![TestLoadout::UnreadableXmlPath])],
        ),
        Case::InvalidSlots => invalid_slots(),
        Case::UndeclaredFields | Case::WrongGroupStorage => header(),
    };
    builder.record(record)
}

pub(super) fn empty(declared: bool) -> DataForgeBuilder {
    let builder = DataForgeBuilder::new().version(8);
    if declared {
        testkit::entity_schema(builder)
    } else {
        builder.structure(TestStruct::new("FixtureOther"))
    }
}

fn header() -> TestRecord {
    TestRecord::new(
        0x1048,
        "SLoadoutAssortment",
        "SLoadoutAssortment.FixtureAssortment",
        "libs/foundry/records/loadoutkits/fixture_assortment.xml",
    )
}

fn complete() -> TestRecord {
    let nested = TestLoadout::Manual(vec![TestLoadoutEntry::empty("nested")]);
    let manual = TestLoadout::Manual(vec![TestLoadoutEntry::empty("mount").loadout(nested)]);
    let tags = TestRequirement::Tags {
        required: Vec::new(),
        banned: Vec::new(),
    };
    let first = TestGroup::new(
        "Body",
        vec![
            manual.clone(),
            TestLoadout::RandomGenerated(vec![0x1048, 0xdead]),
        ],
    )
    .requiring(tags);
    let second = TestGroup::new("Body", vec![manual]);
    testkit::assortment_record_requiring(0x1048, "FixtureAssortment", None, &[first, second])
}

fn invalid_slots() -> TestRecord {
    let manual = TestInstance::new("SItemPortLoadoutManualParams").named("shared");
    let slots = vec![
        TestValue::Struct(manual),
        TestValue::Null,
        TestValue::Struct(TestInstance::new("FixtureOther")),
        TestValue::pointer("shared"),
    ];
    header().value(
        "GroupedLoadouts",
        TestValue::Array(vec![TestValue::Struct(
            TestInstance::new("SGroupedLoadouts")
                .value("Group", TestValue::text("Body"))
                .value("Loadouts", TestValue::Array(slots)),
        )]),
    )
}

fn wrong_group_storage(builder: DataForgeBuilder) -> DataForgeBuilder {
    use p4kx_testkit::TestType;
    builder
        .structure(
            TestStruct::new("SLoadoutAssortment")
                .field(
                    "Requirement",
                    TestType::StrongPointer("SLoadoutRequirementBase".to_owned()),
                )
                .array(
                    "GroupedLoadouts",
                    TestType::Class("SGroupedLoadouts".to_owned()),
                ),
        )
        .structure(
            TestStruct::new("SGroupedLoadouts")
                .field("Group", TestType::String)
                .field(
                    "Requirement",
                    TestType::StrongPointer("SLoadoutRequirementBase".to_owned()),
                )
                .array(
                    "Loadouts",
                    TestType::StrongPointer("SItemPortLoadoutBaseParams".to_owned()),
                ),
        )
        .structure(TestStruct::new("SLoadoutRequirementBase"))
        .structure(TestStruct::new("SItemPortLoadoutBaseParams"))
        .record(header().value(
            "GroupedLoadouts",
            TestValue::Array(vec![TestValue::Struct(
                TestInstance::new("SGroupedLoadouts").value("Group", TestValue::text("Body")),
            )]),
        ))
}
