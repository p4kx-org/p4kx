// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordFailure,
    CatalogRecordSelection, MissionContextValues,
};
use p4kx_extraction::{Archive, EvidenceStatus};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestRecord, TestStruct, TestType, TestValue,
};
use serde::Serialize;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn sparse_broker_retains_unassessed_status_when_detached() -> TestResult {
    const BROKER: &str = "MissionBrokerEntry";
    let database = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new(BROKER).field("fixtureFlag", TestType::Bool))
        .record(
            TestRecord::new(
                1,
                BROKER,
                "MissionBrokerEntry.Sparse",
                "libs/foundry/records/missionbroker/sparse.xml",
            )
            .value("fixtureFlag", TestValue::Bool(true)),
        )
        .build();
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let all = CatalogRecordSelection::All;
    parsed.with_mission_broker_context(all, None, |checked| -> TestResult {
        let [row] = checked.rows.as_slice() else {
            return Err("one sparse checked Broker".into());
        };
        let mut expected = serde_json::to_value(row)?;
        let fields = expected.as_object_mut().ok_or("checked Broker object")?;
        assert!(
            fields
                .insert("evidence".into(), "unassessed".into())
                .is_none(),
            "checked wire fields"
        );
        parsed
            .values_only()
            .with_mission_broker_context(all, None, |values| -> TestResult {
                let [detached] = values.rows.as_slice() else {
                    return Err("one sparse values-only Broker".into());
                };
                assert!(
                    matches!(detached.evidence, EvidenceStatus::Unassessed),
                    "detached status"
                );
                assert_eq!(
                    serde_json::to_value(detached)?,
                    expected,
                    "only the row status differs"
                );
                Ok(())
            })?
    })?
}

pub(super) fn check(
    values: &MissionContextValues<'_, impl Serialize, impl Serialize>,
    rows: impl Serialize,
    coverage: &CatalogRecordCoverage,
    failures: &[CatalogRecordFailure<'_>],
    surveyed: bool,
    tag_failures: &[CatalogRecordFailure<'_>],
) -> TestResult {
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "context status"
    );
    assert_eq!(
        values.selection.skipped_leftovers, coverage.skipped_leftovers,
        "leftover policy"
    );
    assert_eq!(
        values.selection.unreadable_headers, coverage.unreadable_headers,
        "rejected headers"
    );
    assert_eq!(
        values.selection.unreadable_bodies, coverage.unreadable_bodies,
        "rejected bodies"
    );
    assert_eq!(values.contextual_failures, failures, "owner failures");
    assert_eq!(values.tag_ancestry_surveyed, surveyed, "Tag demand");
    assert_eq!(values.tag_failures, tag_failures, "Tag survey failures");
    let contexts: Vec<_> = values
        .rows
        .iter()
        .map(|row| {
            assert!(
                matches!(row.evidence, EvidenceStatus::Unassessed),
                "row status"
            );
            &row.value
        })
        .collect();
    crate::sdk_marker_values::check(
        &[rows],
        &[(
            &values.owners,
            contexts,
            &values.ship_spawns,
            &values.npc_spawns,
            &values.entity_spawns,
            &values.location_queries,
            &values.game_texts,
        )],
    )
}
