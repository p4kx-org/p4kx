// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! A synthetic Archive for the contract facts: one handler with an availability, a template with
//! a contract class, contracts that override parameters at every level, and an intro contract
//! that grants the completion tag another contract requires.

use std::error::Error;
use std::path::{Path, PathBuf};

use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestValue,
};

use crate::facts_structs;

pub(crate) const BARE: u128 = 0x2100_0000_0000_4000_8000_0000_0000_0001;
pub(crate) const OVERRIDDEN: u128 = 0x2100_0000_0000_4000_8000_0000_0000_0002;
pub(crate) const INTRO: u128 = 0x2100_0000_0000_4000_8000_0000_0000_0003;
pub(crate) const GATED: u128 = 0x2100_0000_0000_4000_8000_0000_0000_0004;
pub(crate) const FAILS_ONLY: u128 = 0x2100_0000_0000_4000_8000_0000_0000_0005;
pub(crate) const STRIPPED: u128 = 0x2100_0000_0000_4000_8000_0000_0000_0006;
pub(crate) const SUB: u128 = 0x2200_0000_0000_4000_8000_0000_0000_0001;
pub(crate) const SUB_DIRECT: u128 = 0x2200_0000_0000_4000_8000_0000_0000_0002;
pub(crate) const TAG: u128 = 0x2300_0000_0000_4000_8000_0000_0000_0001;
pub(crate) const FAIL_TAG: u128 = 0x2300_0000_0000_4000_8000_0000_0000_0002;
const TEMPLATE: u128 = 0x2400_0000_0000_4000_8000_0000_0000_0001;
const GENERATOR: u128 = 0x2500_0000_0000_4000_8000_0000_0000_0001;

fn flag(param: &str, value: bool) -> TestValue {
    TestValue::Struct(
        TestInstance::new("ContractBoolParam")
            .value("param", TestValue::text(param))
            .value("value", TestValue::Bool(value)),
    )
}

fn number(param: &str, value: i32) -> TestValue {
    TestValue::Struct(
        TestInstance::new("ContractIntParam")
            .value("param", TestValue::text(param))
            .value("value", TestValue::Int32(value)),
    )
}

fn overrides(bools: Vec<TestValue>, ints: Vec<TestValue>) -> TestValue {
    TestValue::Struct(
        TestInstance::new("ContractParamOverrides")
            .value("boolParamOverrides", TestValue::Array(bools))
            .value("intParamOverrides", TestValue::Array(ints)),
    )
}

fn requires(tags: &[u128]) -> TestValue {
    completion(tags, &[])
}

const EXCLUDED_TAG: u128 = 0x2300_0000_0000_4000_8000_0000_0000_0003;

fn completion(required: &[u128], excluded: &[u128]) -> TestValue {
    let tags = |ids: &[u128]| {
        TestValue::Struct(TestInstance::new("TagList").value(
            "tags",
            TestValue::Array(ids.iter().copied().map(TestValue::Reference).collect()),
        ))
    };
    TestValue::Struct(
        TestInstance::new("ContractPrerequisite_CompletedContractTags")
            .value("requiredCompletedContractTags", tags(required))
            .value("excludedCompletedContractTags", tags(excluded))
            .value("requiredCountValue", TestValue::Int32(1))
            .value("excludedCountValue", TestValue::Int32(0))
            .value("includePrerequisiteWhenSharing", TestValue::Bool(false)),
    )
}

fn grants(success: bool, tag: u128) -> TestValue {
    TestValue::Struct(
        TestInstance::new("ContractResult_CompletionTags")
            .value(
                "missionResults",
                TestValue::Array(vec![TestValue::Struct(
                    TestInstance::new("Bool").value("value", TestValue::Bool(success)),
                )]),
            )
            .value(
                "completionTags",
                TestValue::Array(vec![TestValue::Struct(
                    TestInstance::new("ContractResult_CompletionTag")
                        .value("count", TestValue::Int32(1))
                        .value("tag", TestValue::Reference(tag)),
                )]),
            ),
    )
}

fn terms(time: f32, buy_in: i32, results: Vec<TestValue>) -> TestValue {
    TestValue::Struct(
        TestInstance::new("ContractResultBlock")
            .value("timeToComplete", TestValue::Single(time))
            .value("contractBuyInAmount", TestValue::Int32(buy_in))
            .value("contractResults", TestValue::Array(results)),
    )
}

fn contract(id: u128, name: &str) -> TestInstance {
    TestInstance::new("CareerContract")
        .value("id", TestValue::Guid(id))
        .value("debugName", TestValue::text(name))
        .value("template", TestValue::Reference(TEMPLATE))
}

fn sub_contract(id: u128, name: &str) -> TestInstance {
    TestInstance::new("SubContract")
        .value("id", TestValue::Guid(id))
        .value("debugName", TestValue::text(name))
}

fn calculated(outcomes: &[bool]) -> TestValue {
    TestValue::Struct(TestInstance::new("ContractResult_CalculatedReward").value(
        "missionResults",
        TestValue::Array(outcomes.iter().copied().map(TestValue::Bool).collect()),
    ))
}

fn overridden_contract() -> TestInstance {
    contract(OVERRIDDEN, "Overridden")
        .value("notForRelease", TestValue::Bool(false))
        .value("workInProgress", TestValue::Bool(true))
        .value(
            "paramOverrides",
            overrides(
                vec![
                    flag("OnceOnly", false),
                    flag("Illegal", true),
                    flag("HasPersonalCooldown", false),
                ],
                vec![
                    number("MaxPlayersPerInstance", 4),
                    number("personalCooldownTime", 45),
                ],
            ),
        )
        .value(
            "contractResults",
            terms(25.0, 1500, vec![calculated(&[]), calculated(&[true])]),
        )
        .value(
            "subContracts",
            TestValue::Array(vec![
                TestValue::Struct(
                    sub_contract(SUB, "Sub")
                        .value("notForRelease", TestValue::Bool(true))
                        .value("workInProgress", TestValue::Bool(false))
                        .value(
                            "boolParamOverrides",
                            TestValue::Array(vec![flag("canbeshared", false)]),
                        )
                        .value(
                            "intParamOverrides",
                            TestValue::Array(vec![number("personalcooldowntime", 7)]),
                        )
                        .value(
                            "additionalPrerequisites",
                            TestValue::Array(vec![
                                completion(&[TAG], &[FAIL_TAG]),
                                TestValue::Null,
                                TestValue::Struct(TestInstance::new("ContractPrerequisite")),
                                completion(&[], &[TAG, TAG, EXCLUDED_TAG]),
                            ]),
                        ),
                ),
                TestValue::Struct(sub_contract(SUB_DIRECT, "SubDirect").value(
                    "boolParamOverrides",
                    TestValue::Array(vec![flag("OnceOnly", true)]),
                )),
            ]),
        )
}

fn contracts() -> Vec<TestValue> {
    let bare = contract(BARE, "Bare")
        .value("notForRelease", TestValue::Bool(true))
        .value("workInProgress", TestValue::Bool(false));
    let overridden = overridden_contract();
    let gated = contract(GATED, "Gated").value(
        "additionalPrerequisites",
        TestValue::Array(vec![requires(&[TAG, FAIL_TAG])]),
    );
    let fails_only = contract(FAILS_ONLY, "FailsOnly").value(
        "contractResults",
        terms(
            0.0,
            0,
            vec![grants(false, FAIL_TAG), calculated(&[false, true])],
        ),
    );
    [bare, overridden, gated, fails_only]
        .into_iter()
        .map(TestValue::Struct)
        .collect()
}

fn stripped_handler() -> TestValue {
    TestValue::Struct(
        TestInstance::new("ContractHandler_Bare")
            .value("debugName", TestValue::text("Stripped"))
            .value(
                "contracts",
                TestValue::Array(vec![TestValue::Struct(
                    TestInstance::new("BareContract")
                        .value("id", TestValue::Guid(STRIPPED))
                        .value("debugName", TestValue::text("Stripped")),
                )]),
            ),
    )
}

fn intro_contract() -> TestValue {
    TestValue::Struct(contract(INTRO, "Intro").value(
        "contractResults",
        terms(0.0, 0, vec![grants(true, TAG), calculated(&[])]),
    ))
}

fn handler(faction: TestValue) -> TestValue {
    TestValue::Struct(
        TestInstance::new("ContractHandler_Career")
            .value("notForRelease", TestValue::Bool(true))
            .value("workInProgress", TestValue::Bool(false))
            .value("debugName", TestValue::text("Facts_Career"))
            .value("factionReputation", faction)
            .value(
                "localGeneratorParams",
                TestValue::Struct(
                    TestInstance::new("LocalContractGeneratorParams")
                        .value("scope", TestValue::text("Sector")),
                ),
            )
            .value(
                "defaultAvailability",
                TestValue::Struct(
                    TestInstance::new("ContractAvailability")
                        .value("missionBoardAvailability", TestValue::text("Career"))
                        .value("onceOnly", TestValue::Bool(true))
                        .value("maxPlayersPerInstance", TestValue::Int32(1))
                        .value("canReacceptAfterAbandoning", TestValue::Bool(true))
                        .value("canReacceptAfterFailing", TestValue::Bool(false))
                        .value("hideInMobiGlas", TestValue::Bool(false))
                        .value("hasPersonalCooldown", TestValue::Bool(true))
                        .value("personalCooldownTime", TestValue::Single(120.0))
                        .value("abandonedCooldownTime", TestValue::Single(30.0))
                        .value(
                            "prerequisites",
                            TestValue::Array(vec![requires(&[FAIL_TAG])]),
                        ),
                ),
            )
            .value(
                "contractParams",
                overrides(
                    vec![flag("HideInMobiGlas", true)],
                    vec![number("AbandonedCooldownTime", 15)],
                ),
            )
            .value("contracts", TestValue::Array(contracts()))
            .value("introContracts", TestValue::Array(vec![intro_contract()])),
    )
}

fn template() -> TestRecord {
    TestRecord::new(
        TEMPLATE,
        "ContractTemplate",
        "ContractTemplate.facts",
        "libs/foundry/records/contracts/contracttemplates/facts.xml",
    )
    .value(
        "contractDisplayInfo",
        TestValue::Struct(
            TestInstance::new("ContractDisplayInfo")
                .value("illegal", TestValue::Bool(false))
                .value("preShowObjectives", TestValue::Bool(true)),
        ),
    )
    .value(
        "contractClass",
        TestValue::Struct(TestInstance::new("ContractClass_Contract").value(
            "additionalParams",
            TestValue::Array(vec![TestValue::Struct(
                    TestInstance::new("ActiveContractSettings")
                        .value("canBeShared", TestValue::Bool(true)),
                )]),
        )),
    )
}

fn tag(guid: u128, name: &str) -> TestRecord {
    TestRecord::new(
        guid,
        "Tag",
        format!("Tag.{name}"),
        "libs/foundry/records/tagdatabase/tagdatabase.tagdatabase.xml",
    )
    .value("tagName", TestValue::text(name))
}

const FIRST_APPENDED_RECORD: u32 = 5;

fn database() -> DataForgeBuilder {
    add_contracts(DataForgeBuilder::new().version(8), TestValue::Null)
}

pub(crate) fn add_contracts(builder: DataForgeBuilder, faction: TestValue) -> DataForgeBuilder {
    contracts_without_excluded_target(builder, faction).record(tag(EXCLUDED_TAG, "excluded"))
}

fn contracts_without_excluded_target(
    builder: DataForgeBuilder,
    faction: TestValue,
) -> DataForgeBuilder {
    let builder = facts_structs::add_to(builder);
    builder
        .record(template())
        .record(tag(TAG, "intro_done"))
        .record(tag(FAIL_TAG, "never_granted"))
        .record(
            TestRecord::new(
                GENERATOR,
                "ContractGenerator",
                "ContractGenerator.facts",
                "libs/foundry/records/contracts/contractgenerator/facts.xml",
            )
            .value(
                "generators",
                TestValue::Array(vec![handler(faction), TestValue::Null, stripped_handler()]),
            ),
        )
}

/// Writes the fixture Archive into `dir` and returns its path.
pub(crate) fn write_archive(dir: &Path) -> Result<PathBuf, Box<dyn Error>> {
    write_database(dir, &database())
}

pub(crate) fn write_missing_tag(dir: &Path) -> Result<PathBuf, Box<dyn Error>> {
    write_database(
        dir,
        &contracts_without_excluded_target(DataForgeBuilder::new().version(8), TestValue::Null),
    )
}

fn write_database(dir: &Path, database: &DataForgeBuilder) -> Result<PathBuf, Box<dyn Error>> {
    let path = dir.join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::zstd("Data\\Game2.dcb", database.build()).encrypted())
        .write_to(&path)?;
    Ok(path)
}

#[path = "facts_cooldown_origins.rs"]
mod cooldown_origins;

#[path = "facts_run_terms_origins.rs"]
mod run_terms_origins;

#[path = "facts_layered_origins.rs"]
mod layered_origins;

#[path = "facts_required_intros_origins.rs"]
mod required_intros_origins;
