// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, SourceValueState, TagTreeIssues};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue,
};

use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use crate::catalog_read::original::OriginalValueFact;
use crate::location_template::MissionLocationTemplate;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[derive(Clone, Copy, Debug)]
enum Case {
    Scalar,
    InvalidFlag,
    FailedPrefix,
    FailedCollection,
    UnreadableTag,
    UnreadableTagName,
}

#[test]
fn mission_location_values_observe_only_failed_reads() -> TestResult {
    for (case, attempts, incomplete) in [
        (Case::Scalar, 0, &[][..]),
        (Case::InvalidFlag, 0, &[0][..]),
        (Case::FailedPrefix, 1, &[]),
        (Case::FailedCollection, 1, &[0]),
        (Case::UnreadableTag, 0, &[]),
        (Case::UnreadableTagName, 1, &[]),
    ] {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("location.p4k");
        ArchiveBuilder::new()
            .entry(TestEntry::stored("Data/Game2.dcb", database(case).build()))
            .write_to(&path)?;
        let archive = Archive::open(path)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let selection = CatalogRecordSelection::All;
        let before = OriginalValueFact::observation_count();
        parsed
            .values_only()
            .with_mission_location_templates(selection, None, |values| {
                check(
                    case,
                    &values.rows,
                    values.tag_issues,
                    values.game_texts.len(),
                )
            })??;
        let after = OriginalValueFact::observation_count();
        assert_eq!(
            after - before,
            attempts,
            "only mandatory attempts for {case:?}"
        );
        parsed.with_mission_location_templates(selection, None, |checked| {
            assert_eq!(
                checked.coverage.incomplete_fields, incomplete,
                "checked diagnostic for {case:?}"
            );
            check(
                case,
                &checked.rows,
                checked.tag_issues,
                checked.game_texts.len(),
            )
        })??;
        assert!(
            OriginalValueFact::observation_count() > after,
            "checked observations"
        );
    }
    Ok(())
}

fn check(
    case: Case,
    rows: &[MissionLocationTemplate<'_>],
    issues: Option<TagTreeIssues>,
    text_count: usize,
) -> TestResult {
    let [row] = rows else {
        return Err("one selected location".into());
    };
    if matches!(case, Case::InvalidFlag) {
        assert_eq!(
            row.disabled().state(),
            SourceValueState::Invalid,
            "bad flag"
        );
    } else {
        assert_eq!(row.disabled().value(), Some(&false), "readable flag");
    }
    if matches!(case, Case::FailedCollection) {
        assert_eq!(
            row.names().state(),
            SourceValueState::Unreadable,
            "broken collection"
        );
        return Ok(());
    }
    let [slot] = row.names().value().ok_or("scalar collection")?.as_slice() else {
        return Err("one original name".into());
    };
    let name = slot.value().ok_or("selected variant")?;
    let path = name.tag.path()?;
    let issues = issues.ok_or("selected location needs Tags")?;
    let (unreadable, expected) = match case {
        Case::UnreadableTag => (1, "00000000-0000-0000-0000-000000000002"),
        Case::UnreadableTagName => (0, ""),
        _ => (0, "Leaf"),
    };
    assert_eq!(issues.unreadable(), unreadable, "failed Tag bodies");
    assert_eq!(
        path.value().ok_or("Tag")?.to_string(),
        expected,
        "resolved operand for {case:?}"
    );
    assert_eq!(text_count, 1, "protected name retained");
    Ok(())
}

fn database(case: Case) -> DataForgeBuilder {
    const TAG: u128 = 2;
    let variant = if matches!(case, Case::FailedCollection) {
        broken_pointer()
    } else {
        TestValue::Struct(
            TestInstance::new("Variant")
                .value("tag", TestValue::Reference(TAG))
                .value("string", TestValue::text("@place_name")),
        )
    };
    let mut owners = Vec::new();
    if matches!(case, Case::FailedPrefix) {
        owners.push(broken_pointer());
    }
    owners.push(TestValue::Struct(
        TestInstance::new("Names").value("variants", variant),
    ));
    let (flag_type, flag) = if matches!(case, Case::InvalidFlag) {
        (TestType::String, TestValue::text("false"))
    } else {
        (TestType::Bool, TestValue::Bool(false))
    };
    let data = TestInstance::new("MissionLocationData")
        .value("disabled", flag)
        .value("stringVariants", TestValue::Array(owners));
    let tag = TestRecord::new(
        TAG,
        "Tag",
        "Tag.Leaf",
        "libs/foundry/records/tagdatabase/tagdatabase.tagdatabase.xml",
    );
    let tag = match case {
        Case::UnreadableTag => tag.with_instance_index(u16::MAX),
        Case::UnreadableTagName => tag.value(
            "tagName",
            TestValue::Raw((u32::MAX - 1).to_le_bytes().to_vec()),
        ),
        _ => tag.value("tagName", TestValue::text("Leaf")),
    };
    template_schema(flag_type)
        .record(
            TestRecord::new(
                1,
                "MissionLocationTemplate",
                "MissionLocationTemplate.Fixture",
                "libs/foundry/records/missiondata/pu_locations/templates/fixture.xml",
            )
            .value("locationData", TestValue::Struct(data)),
        )
        .record(tag)
}

fn template_schema(flag_type: TestType) -> DataForgeBuilder {
    DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("MissionLocationTemplate").field(
            "locationData",
            TestType::Class("MissionLocationData".to_owned()),
        ))
        .structure(
            TestStruct::new("MissionLocationData")
                .field("disabled", flag_type)
                .array(
                    "stringVariants",
                    TestType::StrongPointer("Names".to_owned()),
                ),
        )
        .structure(
            TestStruct::new("Names")
                .field("variants", TestType::StrongPointer("Variant".to_owned())),
        )
        .structure(
            TestStruct::new("Variant")
                .field("tag", TestType::Reference)
                .field("string", TestType::Locale),
        )
        .structure(
            TestStruct::new("Tag")
                .field("tagName", TestType::String)
                .array("children", TestType::ReferenceTo("Tag".to_owned())),
        )
}

fn broken_pointer() -> TestValue {
    let mut raw = (u32::MAX - 1).to_le_bytes().to_vec();
    raw.extend(0_u32.to_le_bytes());
    TestValue::Raw(raw)
}
