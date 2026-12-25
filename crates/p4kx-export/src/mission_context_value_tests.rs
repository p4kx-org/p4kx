// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::Archive;
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue,
};

use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use crate::catalog_read::original::OriginalValueFact;

const TEMPLATE: &str = "ContractTemplate";
const BROKER: &str = "MissionBrokerEntry";
const PROPERTY: &str = "MissionProperty";
const BOOLEAN: &str = "MissionPropertyValue_Boolean";
const MODIFIER: &str = "MissionModifier_FactionHostility";
const REQUIREMENTS: &str = "SReputationMissionRequirementsParams";
const TERM: &str = "SReputationMissionGiverRequirementParams";
const OWNER: u128 = 3;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[test]
fn readable_contexts_skip_optional_field_observations() -> TestResult {
    let directory = tempfile::tempdir()?;
    let archive = open_contexts(directory.path())?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let all = CatalogRecordSelection::All;
    let before = OriginalValueFact::observation_count();
    parsed
        .values_only()
        .with_contract_template_context(all, None, |values| -> TestResult {
            let [row] = values.rows.as_slice() else {
                return Err("one readable Template".into());
            };
            let context = &row.value.context;
            assert_eq!(context.value_meanings.len(), 1, "property kind");
            let owner = context.owner.as_ref().ok_or("linked owner")?;
            assert_eq!(
                owner.class_name.value().copied(),
                Some("Local"),
                "owner class"
            );
            assert!(values.contextual_failures.is_empty(), "readable Template");
            Ok(())
        })??;
    assert_eq!(
        OriginalValueFact::observation_count(),
        before,
        "Template selectors"
    );
    parsed
        .values_only()
        .with_mission_broker_context(all, None, |values| -> TestResult {
            let [row] = values.rows.as_slice() else {
                return Err("one readable Broker".into());
            };
            let broker = &row.value;
            assert_eq!(broker.context.modifiers.len(), 1, "modifier kind");
            assert_eq!(broker.context.vocabularies.len(), 1, "faction reaction");
            let [term] = broker.standing_requirements.as_slice() else {
                return Err("one standing requirement".into());
            };
            assert!(term.comparison.is_some(), "standing comparison");
            assert!(values.contextual_failures.is_empty(), "readable Broker");
            Ok(())
        })??;
    assert_eq!(
        OriginalValueFact::observation_count(),
        before,
        "Broker selectors"
    );
    parsed.with_mission_broker_context(all, None, |checked| {
        assert_eq!(checked.rows.len(), 1, "checked context");
    })?;
    assert!(
        OriginalValueFact::observation_count() > before,
        "checked selectors"
    );
    Ok(())
}

fn database() -> Vec<u8> {
    let pointer = |name: &str| TestType::StrongPointer(name.to_owned());
    DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new(BOOLEAN).field("value", TestType::Bool))
        .structure(
            TestStruct::new(PROPERTY)
                .field("missionVariableName", TestType::String)
                .field("value", pointer(BOOLEAN)),
        )
        .structure(
            TestStruct::new(TEMPLATE)
                .field("owner", TestType::Reference)
                .array("contractProperties", TestType::Class(PROPERTY.to_owned())),
        )
        .structure(TestStruct::new(MODIFIER).field("myReaction", TestType::String))
        .structure(TestStruct::new(TERM).field("comparison", TestType::String))
        .structure(TestStruct::new(REQUIREMENTS).array("expression", pointer(TERM)))
        .structure(
            TestStruct::new(BROKER)
                .array("modifiers", pointer(MODIFIER))
                .field("reputationRequirements", pointer(REQUIREMENTS)),
        )
        .structure(TestStruct::new("Owner").field("flag", TestType::Bool))
        .record(template())
        .record(broker())
        .record(TestRecord::new(
            OWNER,
            "Owner",
            "Owner.Local",
            "owners/local.xml",
        ))
        .build()
}

fn open_contexts(directory: &std::path::Path) -> TestResult<Archive> {
    let path = directory.join("contexts.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database()))
        .write_to(&path)?;
    Ok(Archive::open(path)?)
}

fn template() -> TestRecord {
    let boolean = TestInstance::new(BOOLEAN).value("value", TestValue::Bool(true));
    let property = TestInstance::new(PROPERTY)
        .value("missionVariableName", TestValue::text("Flag"))
        .value("value", TestValue::Struct(boolean));
    TestRecord::new(
        1,
        TEMPLATE,
        "ContractTemplate.Local",
        "libs/foundry/records/contracts/contracttemplates/local.xml",
    )
    .value(
        "contractProperties",
        TestValue::Array(vec![TestValue::Struct(property)]),
    )
    .value("owner", TestValue::Reference(OWNER))
}

fn broker() -> TestRecord {
    let modifier = TestInstance::new(MODIFIER).value("myReaction", TestValue::text("Friendly"));
    let term = TestInstance::new(TERM).value("comparison", TestValue::text("GreaterThan"));
    let requirements = TestInstance::new(REQUIREMENTS).value(
        "expression",
        TestValue::Array(vec![TestValue::Struct(term)]),
    );
    TestRecord::new(
        2,
        BROKER,
        "MissionBrokerEntry.Local",
        "libs/foundry/records/missionbroker/local.xml",
    )
    .value(
        "modifiers",
        TestValue::Array(vec![TestValue::Struct(modifier)]),
    )
    .value("reputationRequirements", TestValue::Struct(requirements))
}
