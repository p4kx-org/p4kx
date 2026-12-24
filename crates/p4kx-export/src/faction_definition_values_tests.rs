// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, Language};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue,
};

use crate::build::original_input::test_support::TestResult;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use crate::catalog_read::original::OriginalValueFact;
use crate::options::CatalogStage;
use crate::variants::observation::Observer;

#[test]
fn faction_and_scope_values_skip_optional_observations_and_inspections() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("factions.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database().build()))
        .entry(TestEntry::stored(
            Language::English.global_ini_path(),
            b"label=Name",
        ))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    session.with_localized_queries(None, |parsed| -> TestResult {
        let all = CatalogRecordSelection::All;
        let observer = Observer::default();
        let stage = CatalogStage::ExportHealth;
        let _ = observer.phase(stage);
        let before = OriginalValueFact::observation_count();
        let values = parsed.values_only();
        values.with_factions(all, None, |batch| {
            assert_eq!(batch.public_names.len(), 1, "faction name");
        })?;
        values.with_contract_scopes(all, None, |batch| {
            assert_eq!(batch.public_names.len(), 1, "scope label");
        })?;
        values.with_faction_identities(all, None, |batch| {
            assert_eq!(batch.game_texts.len(), 1, "protected identity name");
        })?;
        let unassessed = observer.phase(stage).ok_or("values survey")?;
        assert_eq!(unassessed.reads.inspections, 0, "no field inspection");
        assert_eq!(
            OriginalValueFact::observation_count(),
            before,
            "all fields readable"
        );

        parsed.with_factions(all, None, |_| ())?;
        parsed.with_contract_scopes(all, None, |_| ())?;
        let checked = observer.phase(stage).ok_or("checked survey")?;
        assert_eq!(
            checked.reads.inspections, 2,
            "one inspection per selected owner"
        );
        let before_identity = OriginalValueFact::observation_count();
        assert!(
            before_identity > before,
            "checked faction and scope observations"
        );
        parsed.with_faction_identities(all, None, |_| ())?;
        assert!(
            OriginalValueFact::observation_count() > before_identity,
            "checked identity observations"
        );
        Ok(())
    })
}

fn database() -> DataForgeBuilder {
    const SCOPE: &str = "ContractScopeGlobalParams";
    const ITEM: &str = "ContractScope_Item";
    const NAME: &str = "@label";
    let mut database = DataForgeBuilder::new().version(8);
    for (guid, family) in [(1, "Faction"), (2, "FactionIdentity")] {
        database = database
            .structure(TestStruct::new(family).field("name", TestType::Locale))
            .record(
                TestRecord::new(
                    guid,
                    family,
                    format!("{family}.Fixture"),
                    format!("fixture/{family}.xml"),
                )
                .value("name", TestValue::text(NAME)),
            );
    }
    database
        .structure(TestStruct::new(ITEM).field("displayName", TestType::Locale))
        .structure(
            TestStruct::new(SCOPE).field("location", TestType::StrongPointer(ITEM.to_owned())),
        )
        .record(
            TestRecord::new(
                3,
                SCOPE,
                "ContractScopeGlobalParams.Fixture",
                "fixture/scope.xml",
            )
            .value(
                "location",
                TestValue::Struct(
                    TestInstance::new(ITEM).value("displayName", TestValue::text(NAME)),
                ),
            ),
        )
}
