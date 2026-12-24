// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::mission_broker_context::MissionBrokerContextSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordFailure, CatalogRecordSelection,
    DatasetAvailability, ParsedCatalogQueries,
};
use p4kx_export::{CatalogError, CatalogOptions, CatalogPublicationMode, build_catalog};
use p4kx_extraction::{Archive, DataForgeEntry, Filter, SourceValueState};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestValue,
};
use serde_json::Value;

use super::generator_query::{ENTITIES, LOCATIONS, NPCS, SHIPS};
use super::pool_query_checks::{check_npc_name, registered_pool_rows};
use super::{
    REPUTATION_REWARD, array, broker, english, location, npc, reference, ships, structures,
    tag_records, template_parts, template_values,
};
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

type TestResult = Result<(), Box<dyn Error>>;

#[derive(Clone, Copy)]
enum Fault {
    None,
    Reward,
    Declaration,
}

#[test]
fn broker_context_pools_match_normal_catalog_first_winning_broker() -> TestResult {
    check(Fault::None)
}

#[test]
fn broker_context_pools_keep_unreadable_reward_and_exclude_failed_declaration() -> TestResult {
    check(Fault::Reward)?;
    check(Fault::Declaration)
}

fn check(fault: Fault) -> TestResult {
    let Fixture {
        _folder,
        archive,
        earlier_guid,
        later_guid,
    } = fixture(fault)?;
    let producer = producer(&archive, fault)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    parsed.with_mission_broker_context(CatalogRecordSelection::All, None, |snapshot| {
        check_values(&parsed, &snapshot)?;
        assert!(matches!(
            snapshot.availability,
            DatasetAvailability::Available
        ));
        assert_eq!(
            snapshot.owners.len(),
            2,
            "both physical owners remain visible"
        );
        assert_eq!(snapshot.coverage.skipped_leftovers, 1);
        compare_pools(&snapshot, &producer.markers)?;
        match fault {
            Fault::None => check_accepted(&snapshot, &producer, earlier_guid),
            Fault::Reward => check_unreadable_reward(&snapshot, &producer, earlier_guid),
            Fault::Declaration => {
                check_failed_declaration(&snapshot, &producer, earlier_guid, later_guid)
            }
        }
    })??;
    if matches!(fault, Fault::None) {
        check_later_owner(&archive, &parsed, later_guid)?;
    }
    if matches!(fault, Fault::Declaration) {
        parsed.with_mission_broker_context(
            CatalogRecordSelection::RecordIndex(earlier_guid),
            None,
            |snapshot| check_rejected_selection(&snapshot),
        )?;
    }
    Ok(())
}

fn check_later_owner(
    archive: &Archive,
    parsed: &ParsedCatalogQueries<'_>,
    later_guid: u32,
) -> TestResult {
    let filter = Filter::new("later_guid");
    let mut options = CatalogOptions::new(UNIX_EPOCH);
    options.filter = Some(&filter);
    let producer = FixtureCatalogs::build(archive, &DataForgeEntry::read(archive)?, options)?;
    parsed.with_mission_broker_context(
        CatalogRecordSelection::RecordIndex(later_guid),
        None,
        |snapshot| {
            assert_eq!(snapshot.rows.len(), 1, "scoped physical Broker");
            assert_eq!(snapshot.owners.len(), 1, "no unselected original Broker");
            compare_pools(&snapshot, &producer.markers)?;
            check_npc_name(
                &producer,
                &snapshot.npc_spawns,
                &snapshot.game_texts,
                later_guid,
            )
        },
    )?
}

struct Fixture {
    _folder: tempfile::TempDir,
    archive: Archive,
    earlier_guid: u32,
    later_guid: u32,
}

fn fixture(fault: Fault) -> Result<Fixture, Box<dyn Error>> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    let tags = tag_records();
    let later_guid = u32::try_from(tags.len())?;
    let earlier_guid = later_guid + 1;
    let data = tags
        .into_iter()
        .chain([
            entry(2, "later_guid", Fault::None),
            entry(1, "earlier_guid", fault),
            template_parts::owner(),
            broker::leftover(),
        ])
        .fold(
            structures::structures(DataForgeBuilder::new().version(8)),
            DataForgeBuilder::record,
        );
    let data = match fault {
        Fault::Reward => data.record(broker::reward_record().with_instance_index(u16::MAX)),
        _ => data,
    };
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", data.build()).encrypted())
        .entry(english())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    Ok(Fixture {
        _folder: folder,
        archive,
        earlier_guid,
        later_guid,
    })
}

fn check_accepted(
    snapshot: &MissionBrokerContextSnapshot<'_>,
    producer: &FixtureCatalogs,
    winner: u32,
) -> TestResult {
    assert_eq!(snapshot.rows.len(), 2);
    assert_eq!(
        snapshot.contextual_failures,
        [] as [CatalogRecordFailure<'_>; 0]
    );
    assert_eq!(
        snapshot.reward_failures,
        [] as [CatalogRecordFailure<'_>; 0]
    );
    check_npc_name(producer, &snapshot.npc_spawns, &snapshot.game_texts, winner)
}

fn check_unreadable_reward(
    snapshot: &MissionBrokerContextSnapshot<'_>,
    producer: &FixtureCatalogs,
    winner: u32,
) -> TestResult {
    assert_eq!(
        snapshot.rows.len(),
        2,
        "a recoverable Reward keeps both contexts"
    );
    assert_eq!(
        snapshot.contextual_failures,
        [] as [CatalogRecordFailure<'_>; 0]
    );
    assert_eq!(snapshot.reward_failures.len(), 1);
    let row = snapshot
        .rows
        .iter()
        .find(|row| row.broker().physical().record_index() == winner)
        .ok_or("Broker with the unreadable reward dependency")?;
    let [result] = row.reputation_results() else {
        return Err("expected one original reward result".into());
    };
    let [reward] = result.amounts() else {
        return Err("expected one original reward amount".into());
    };
    assert_eq!(
        reward.amount().ok_or("retained reward amount")?.state(),
        SourceValueState::Unreadable
    );
    check_npc_name(producer, &snapshot.npc_spawns, &snapshot.game_texts, winner)
}

fn check_failed_declaration(
    snapshot: &MissionBrokerContextSnapshot<'_>,
    producer: &FixtureCatalogs,
    rejected: u32,
    winner: u32,
) -> TestResult {
    assert_eq!(
        snapshot.rows.len(),
        1,
        "a required declaration prevents its context"
    );
    let [failure] = snapshot.contextual_failures.as_slice() else {
        return Err("expected one required Broker declaration failure".into());
    };
    assert_eq!(failure.record().index(), rejected);
    assert_eq!(
        snapshot.reward_failures,
        [] as [CatalogRecordFailure<'_>; 0]
    );
    check_npc_name(producer, &snapshot.npc_spawns, &snapshot.game_texts, winner)
}

fn check_rejected_selection(snapshot: &MissionBrokerContextSnapshot<'_>) {
    assert_marker_inventory(&snapshot.source_inventory);
    assert!(matches!(
        snapshot.availability,
        DatasetAvailability::Available
    ));
    assert_eq!(
        snapshot.owners.len(),
        1,
        "the original rejected Broker remains visible"
    );
    assert_eq!(snapshot.contextual_failures.len(), 1);
    assert!(snapshot.rows.is_empty());
    assert!(snapshot.ship_spawns.is_empty());
    assert!(snapshot.npc_spawns.is_empty());
    assert!(snapshot.entity_spawns.is_empty());
    assert!(snapshot.location_queries.is_empty());
}

fn producer(archive: &Archive, fault: Fault) -> Result<FixtureCatalogs, Box<dyn Error>> {
    let mut options = CatalogOptions::new(UNIX_EPOCH);
    if !matches!(fault, Fault::None) {
        for normal in [
            build_catalog(archive, &options),
            build_catalog(archive, options.with_full_provenance()),
        ] {
            assert!(
                matches!(normal, Err(CatalogError::IncompleteExport(_))),
                "missing required input prevents publication in either Normal profile"
            );
        }
        options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    }
    FixtureCatalogs::build(archive, &DataForgeEntry::read(archive)?, options)
}

fn compare_pools(snapshot: &MissionBrokerContextSnapshot<'_>, producer: &Value) -> TestResult {
    assert_marker_inventory(&snapshot.source_inventory);
    let contexts = producer
        .pointer("/configurations/missionBrokerEntries/rows")
        .and_then(Value::as_array)
        .ok_or("producer Broker configurations")?;
    assert_eq!(
        snapshot.rows.len(),
        contexts.len(),
        "same accepted Broker owners"
    );
    for (path, kind, bytes) in [
        (SHIPS, "ships", serde_json::to_vec(&snapshot.ship_spawns)?),
        (NPCS, "npcs", serde_json::to_vec(&snapshot.npc_spawns)?),
        (
            ENTITIES,
            "entities",
            serde_json::to_vec(&snapshot.entity_spawns)?,
        ),
        (
            LOCATIONS,
            "location",
            serde_json::to_vec(&snapshot.location_queries)?,
        ),
    ] {
        let rows: Vec<Value> = serde_json::from_slice(&bytes)?;
        let expected = registered_pool_rows(producer, contexts, path, kind)?;
        assert_eq!(rows.len(), 1, "only one admitted content row at {path}");
        assert_eq!(
            rows.iter().collect::<Vec<_>>(),
            expected,
            "producer rows at {path}"
        );
    }
    Ok(())
}

fn entry(guid: u128, name: &str, fault: Fault) -> TestRecord {
    let rejected = matches!(fault, Fault::Declaration);
    let group = if rejected {
        "rejected group"
    } else {
        "shared group"
    };
    let limit = if rejected { 7 } else { 2 };
    let mut properties = vec![
        ships("Ship", "", Some(limit)),
        npc::npcs("Npc", "", Some((group, npc::NpcKind::Full))),
        npc::entities("Entity", "", Some(group)),
        location("Location", "", Some((1, limit))),
    ];
    if rejected {
        properties.push(template_values::mystery_location("Unsupported", true));
    }
    let mut record = broker::entry(
        guid,
        name,
        &format!("libs/foundry/records/missionbroker/{name}.xml"),
    )
    .value("properties", array(properties));
    if matches!(fault, Fault::Reward) {
        let amount = TestInstance::new("ReputationAmountEntry")
            .value("reward", reference(REPUTATION_REWARD));
        let result = TestInstance::new("ReputationResultSet")
            .value("reputationAmounts", array(vec![TestValue::Struct(amount)]));
        record = record.value(
            "missionResultReputationRewards",
            array(vec![TestValue::Struct(result)]),
        );
    }
    record
}

fn check_values(
    parsed: &ParsedCatalogQueries<'_>,
    checked: &MissionBrokerContextSnapshot<'_>,
) -> TestResult {
    parsed.values_only().with_mission_broker_context(
        CatalogRecordSelection::All,
        None,
        |values| -> TestResult {
            assert_eq!(
                values.reward_failures, checked.reward_failures,
                "observed reward failures"
            );
            assert_eq!(
                values.available_languages, checked.available_languages,
                "locale reads"
            );
            assert_eq!(
                values.localization_notes, checked.localization_notes,
                "locale diagnostics"
            );
            for row in &values.rows {
                let owner = values
                    .owner(row.value.broker())
                    .ok_or("physical context owner")?;
                assert_eq!(
                    owner.header().guid().origin().evidence_mode(),
                    p4kx_extraction::EvidenceMode::ValuesOnly,
                    "unassessed owner"
                );
            }
            super::context_values::check(
                &values,
                (
                    &checked.owners,
                    &checked.rows,
                    &checked.ship_spawns,
                    &checked.npc_spawns,
                    &checked.entity_spawns,
                    &checked.location_queries,
                    &checked.game_texts,
                ),
                &checked.coverage,
                &checked.contextual_failures,
                checked.tag_ancestry_surveyed,
                &checked.tag_failures,
            )
        },
    )?
}
