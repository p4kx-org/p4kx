// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::Archive;
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestRecord, TestStruct, TestType, TestValue,
};

use super::owner_visit::MissionOwnerDefinitionSelection;
use super::{MissionDefinitionFamily, MissionDefinitionRows, MissionDefinitionSelection};
use crate::catalog_queries::mission_properties::{
    MissionPropertyOwnerFamily, MissionPropertySelection,
};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use crate::catalog_read::original::OriginalValueFact;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn mission_values_observe_only_unreadable_inputs() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("mission-values.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database().build()))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    for (index, attempts) in [(0, 0), (1, 1)] {
        let selection = CatalogRecordSelection::RecordIndex(index);
        let before = OriginalValueFact::observation_count();
        check_owner(&parsed, selection)?;
        let after = OriginalValueFact::observation_count();
        assert_eq!(
            after - before,
            attempts * 4,
            "one mandatory read per owner query for record {index}"
        );
        let definitions = MissionDefinitionSelection::new(
            MissionDefinitionFamily::MissionBrokerEntries,
            selection,
        );
        parsed.with_mission_definitions(definitions, None, |checked| {
            assert_eq!(
                checked.coverage.incomplete_fields.len(),
                attempts,
                "checked coverage for record {index}"
            );
        })?;
        assert!(
            OriginalValueFact::observation_count() > after,
            "checked read retains observations"
        );
    }
    let before = OriginalValueFact::observation_count();
    parsed
        .values_only()
        .with_mission_types(CatalogRecordSelection::All, None, |types| {
            assert_eq!(types.rows.len(), 1, "one selected mission type");
            assert_eq!(types.game_texts.len(), 1, "one protected name");
        })?;
    assert_eq!(
        OriginalValueFact::observation_count(),
        before,
        "no name receipts"
    );
    Ok(())
}

fn check_owner(parsed: &ParsedCatalogQueries<'_>, selection: CatalogRecordSelection) -> TestResult {
    let values = parsed.values_only();
    let definitions =
        MissionDefinitionSelection::new(MissionDefinitionFamily::MissionBrokerEntries, selection);
    values.with_mission_definitions(definitions, None, |result| -> TestResult {
        let MissionDefinitionRows::MissionBrokerEntries(rows) = result.rows else {
            return Err("wrong definition family".into());
        };
        assert_eq!(rows.len(), 1, "one selected owner");
        Ok(())
    })??;
    let properties =
        MissionPropertySelection::new(MissionPropertyOwnerFamily::MissionBrokerEntries, selection);
    values.with_mission_properties(properties, None, |result| {
        assert_eq!(result.sources.len(), 1, "one original arena");
    })?;
    let owners = MissionOwnerDefinitionSelection::MissionBrokerEntries(selection);
    let summary =
        values.visit_mission_owner_definitions(owners, None, |_| -> TestResult { Ok(()) })?;
    assert_eq!(summary.owner_count, 1, "one visited definition");
    let summary = values.visit_mission_properties(selection, None, |_| -> TestResult { Ok(()) })?;
    assert_eq!(summary.owner_count, 1, "one visited property owner");
    Ok(())
}

fn database() -> DataForgeBuilder {
    const BROKER: &str = "MissionBrokerEntry";
    let broker = |guid, flag| {
        TestRecord::new(
            guid,
            BROKER,
            format!("MissionBrokerEntry.Owner{guid}"),
            format!("libs/foundry/records/missionbroker/owner{guid}.xml"),
        )
        .value("fixtureFlag", flag)
    };
    DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new(BROKER).field("fixtureFlag", TestType::Bool))
        .structure(TestStruct::new("MissionType").field("LocalisedTypeName", TestType::Locale))
        .record(broker(1, TestValue::Bool(true)))
        .record(broker(2, TestValue::Raw(vec![3])))
        .record(
            TestRecord::new(
                3,
                "MissionType",
                "MissionType.missiontype.fixture",
                "libs/foundry/records/missiontype/fixture.xml",
            )
            .value("LocalisedTypeName", TestValue::text("@fixture_type")),
        )
}
