// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::Kind;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue,
};
use serde_json::Value;

use super::{TestResult, record_indices, verify_scenarios};

const FACTION: &str = "Faction";
const SCENARIO: &str = "ScenarioProgress";
const TIERS: &str = "SScenarioProgressRewardsTiers";
const SECURITY: u128 = 1;
const CIVIL: u128 = 2;
const MISSING: u128 = 3;
const INCLUDED_SCENARIO: u128 = 4;
const OUTSIDE_SCENARIO: u128 = 5;

#[test]
fn faction_scenario_oracle_rejects_missing_records_and_reordered_slots() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(
            "Data/Game2.dcb",
            scenario_fixture().build(),
        ))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let factions = record_indices(&forge, Kind::Factions)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    session.with_contract_scenarios(
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            let counts = verify_scenarios(&forge, &snapshot.rows, &factions)?;
            assert_eq!(counts.records, 1, "the outside-path scenario is excluded");
            assert_eq!(counts.slots, 4, "every original position is checked");
            assert_eq!(
                counts.resolved, 3,
                "the repeated Faction still occupies two slots"
            );
            assert_eq!(counts.dangling, 1, "the unmatched GUID is preserved");
            let failure = verify_scenarios(&forge, &[] as &[Value], &factions)
                .err()
                .ok_or("omitting the entire scenario must fail")?;
            assert_eq!(
                failure.to_string(),
                "query omitted an original ScenarioProgress Record",
                "the independent owner census detects the omission"
            );
            let mut rows = snapshot
                .rows
                .iter()
                .map(serde_json::to_value)
                .collect::<Result<Vec<_>, _>>()?;
            let tiers = rows
                .first_mut()
                .and_then(|row| row.pointer_mut("/factionRewardTiers/value"))
                .and_then(Value::as_array_mut)
                .ok_or("fixture tier positions")?;
            tiers.swap(0, 1);
            let failure = verify_scenarios(&forge, &rows, &factions)
                .err()
                .ok_or("swapping distinct original Factions must fail")?;
            assert_eq!(
                failure.to_string(),
                "scenario Faction link differs from its original slot",
                "the value comparison detects the swapped positive positions"
            );
            Ok(())
        },
    )?
}

fn scenario_fixture() -> DataForgeBuilder {
    let tiers = [SECURITY, CIVIL, SECURITY, MISSING]
        .into_iter()
        .map(|guid| {
            TestValue::Struct(TestInstance::new(TIERS).value("faction", TestValue::Reference(guid)))
        })
        .collect();
    DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new(FACTION))
        .structure(
            TestStruct::new(SCENARIO)
                .array("factionRewardTiers", TestType::Class(TIERS.to_owned())),
        )
        .structure(
            TestStruct::new(TIERS).field("faction", TestType::ReferenceTo(FACTION.to_owned())),
        )
        .record(TestRecord::new(
            SECURITY,
            FACTION,
            "Faction.FixtureSecurity",
            "libs/foundry/records/factions/fixture_security.xml",
        ))
        .record(TestRecord::new(
            CIVIL,
            FACTION,
            "Faction.FixtureCivil",
            "libs/foundry/records/factions/fixture_civil.xml",
        ))
        .record(
            TestRecord::new(
                INCLUDED_SCENARIO,
                SCENARIO,
                "ScenarioProgress.Fixture",
                "libs/foundry/records/contracts/contractscenarios/fixture.xml",
            )
            .value("factionRewardTiers", TestValue::Array(tiers)),
        )
        .record(TestRecord::new(
            OUTSIDE_SCENARIO,
            SCENARIO,
            "ScenarioProgress.FixtureOutsideScope",
            "libs/foundry/records/synthetic/outside_scenario.xml",
        ))
}
