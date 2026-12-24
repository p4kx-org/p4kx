// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::convert;
use std::error::Error;

use p4kx_extraction::{
    Archive, CancelToken, DataForgeEntry, EvidenceMode, EvidenceStatus, SourceValueState,
};
use p4kx_testkit::{ArchiveBuilder, TestEntry, TestRecord};

use super::super::markers;
use super::WeaponAnimationValues;
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    ParsedCatalogQueries, sdk_scope,
};
use crate::catalog_read::original::{EntryCapture, OriginalValueFact};

#[path = "equipment_weapon_animation_xml_tests.rs"]
mod xml;

#[path = "../tests/it/weapon_player_animation_fixture.rs"]
mod fixture;

type TestResult = Result<(), Box<dyn Error>>;

fn with_archive(
    database: Vec<u8>,
    documents: impl IntoIterator<Item = TestEntry>,
    check: impl FnOnce(&Archive, &DataForgeEntry, &ParsedCatalogQueries<'_>) -> TestResult,
) -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("animations.p4k");
    let mut builder =
        ArchiveBuilder::new().entry(TestEntry::stored("Data/Game2.dcb", database).encrypted());
    for document in documents {
        builder = builder.entry(document);
    }
    builder.write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let entry = DataForgeEntry::read(&archive)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    check(&archive, &entry, &session.parsed(None)?)
}

fn check_candidates(candidates: &WeaponAnimationValues) -> TestResult {
    assert!(
        matches!(candidates.evidence, EvidenceStatus::Unassessed),
        "candidate status"
    );
    assert_eq!(
        candidates.player_state,
        Some(SourceValueState::Present),
        "physical Player"
    );
    assert!(
        candidates.failed_entries.is_empty(),
        "all reached documents read successfully"
    );
    let [first, second] = candidates.rows.as_slice() else {
        return Err("two original option positions".into());
    };
    assert_ne!(
        first.option_position().value(),
        second.option_position().value(),
        "distinct physical options"
    );
    assert_eq!(
        first.tag_evidence().origin().evidence_mode(),
        EvidenceMode::ValuesOnly,
        "nested field"
    );
    assert_eq!(
        first.tag_evidence().origin().contains_encrypted_source(),
        None,
        "no encryption assertion"
    );
    assert!(
        !first.tag_evidence().origin().source_set_complete(),
        "no completeness assertion"
    );
    Ok(())
}

#[test]
fn values_keep_all_graph_paths_and_candidates_without_optional_observations() -> TestResult {
    with_archive(fixture::database(), fixture::documents(), |_, _, parsed| {
        let fields = OriginalValueFact::observation_count();
        let entries = EntryCapture::optional_observation_count();
        let values = parsed.values_only();
        let graph = values.with_player_weapon_animation_sources(None, |result| {
            assert!(
                matches!(result.evidence, EvidenceStatus::Unassessed),
                "graph status"
            );
            assert!(
                result.failed_entries.is_empty(),
                "the missing branch had no physical read"
            );
            assert_eq!(result.sources.scopes.len(), 3, "all reached databases");
            serde_json::to_value(result.sources)
        })??;
        let candidates =
            values.with_weapon_animation_candidates(fixture::WEAPON, None, convert::identity)?;
        check_candidates(&candidates)?;
        assert_eq!(
            EntryCapture::optional_observation_count(),
            entries,
            "no optional XML or directory field uses"
        );
        assert_eq!(
            OriginalValueFact::observation_count(),
            fields,
            "no optional Item or Player field uses"
        );

        let checked_graph = parsed.with_player_weapon_animation_sources(None, |snapshot| {
            serde_json::to_value(snapshot.sources)
        })??;
        let checked_rows =
            parsed.with_weapon_animation_candidates(fixture::WEAPON, None, |snapshot| {
                for row in &snapshot.rows {
                    assert_eq!(
                        row.tag_evidence().origin().contains_encrypted_source(),
                        Some(true),
                        "checked encryption marker"
                    );
                }
                snapshot.rows
            })?;
        assert!(
            EntryCapture::optional_observation_count() > entries,
            "checked XML observations"
        );
        assert!(
            OriginalValueFact::observation_count() > fields,
            "checked field observations"
        );
        markers::check(&[checked_graph], &[graph])?;
        markers::check(&checked_rows, &candidates.rows)
    })
}

#[test]
fn duplicate_guid_visit_preserves_order_and_unreadable_selection() -> TestResult {
    const DUPLICATE: u32 = 3;
    const UNREADABLE: u32 = 4;
    const WEAPON_INSTANCE: u16 = 1;
    let mut records = fixture::records("Animations/TestController.xml", "Animations/TestRoot.adb");
    for instance in [WEAPON_INSTANCE, u16::MAX] {
        records = records.record(
            TestRecord::new(
                fixture::WEAPON_GUID,
                p4kx_assembly::ENTITY_TYPE,
                format!("EntityClassDefinition.Copy{instance}"),
                format!("libs/foundry/records/entities/scitem/weapons/copy{instance}.xml"),
            )
            .with_instance_index(instance),
        );
    }
    with_archive(records.build(), fixture::documents(), |_, entry, parsed| {
        let forge = entry.open()?;
        let weapon = forge.record(fixture::WEAPON).ok_or("physical weapon")?;
        let selection = CatalogRecordSelection::Guid(weapon.guid());
        let mut owners = Vec::new();
        let fields = OriginalValueFact::observation_count();
        let entries = EntryCapture::optional_observation_count();
        let summary = parsed.values_only().visit_weapon_animation_candidates(
            selection,
            None,
            |row| -> TestResult {
                owners.push(*row.weapon_record_index().value().ok_or("weapon index")?);
                Ok(())
            },
        )?;
        assert_eq!(
            owners,
            [fixture::WEAPON, DUPLICATE, fixture::WEAPON, DUPLICATE],
            "both owners per option"
        );
        assert_eq!(summary.row_count, owners.len(), "all delivered rows");
        assert_eq!(
            summary.selection.unreadable_bodies,
            [UNREADABLE],
            "unreadable duplicate"
        );
        assert!(
            matches!(summary.evidence, EvidenceStatus::Unassessed),
            "visit status"
        );
        assert_eq!(
            OriginalValueFact::observation_count(),
            fields,
            "no Record field observations"
        );
        assert_eq!(
            EntryCapture::optional_observation_count(),
            entries,
            "no XML field observations"
        );
        Ok(())
    })
}

#[test]
fn mixed_attachments_keep_original_slots_and_repeated_weapon_tokens() -> TestResult {
    let database = fixture::records_with_components(
        "Animations/TestController.xml",
        "Animations/TestRoot.adb",
        vec![
            fixture::attachment("Cargo", "matching_tag"),
            fixture::attachment("weaponpersonal", "MATCHING_TAG matching_tag"),
            fixture::attachment("WeaponPersonal", "different"),
            fixture::attachment("WeaponPersonal", "matching_tag"),
        ],
    )
    .build();
    with_archive(database, fixture::documents(), |_, _, parsed| {
        let values = parsed.values_only().with_weapon_animation_candidates(
            fixture::WEAPON,
            None,
            convert::identity,
        )?;
        let mut matches = Vec::new();
        for row in &values.rows {
            let slot = row
                .attachment_component_ordinal()
                .value()
                .ok_or("physical slot")?;
            matches.push((*slot, row.matches().len()));
        }
        assert_eq!(
            matches,
            [(1, 2), (3, 1), (1, 2), (3, 1)],
            "each option follows the original component order and preserves both matching tokens"
        );
        let checked =
            parsed.with_weapon_animation_candidates(fixture::WEAPON, None, |result| result.rows)?;
        markers::check(&checked, &values.rows)
    })
}

#[test]
fn player_graph_is_independent_of_item_admission() -> TestResult {
    with_archive(
        fixture::database_without_weapon(),
        fixture::documents(),
        |_, _, parsed| {
            parsed
                .values_only()
                .with_player_weapon_animation_sources(None, |result| {
                    assert_eq!(
                        result.sources.databases.len(),
                        3,
                        "Player query needs no weapon"
                    );
                })?;
            Ok(())
        },
    )
}

#[test]
fn non_weapon_skips_graph_and_visits_stop_at_cancellation_or_error() -> TestResult {
    with_archive(fixture::database(), fixture::documents(), |_, _, parsed| {
        let values = parsed.values_only();
        let (other, reads) = sdk_scope::observe(|| {
            values.with_weapon_animation_candidates(fixture::OTHER_ITEM, None, convert::identity)
        })?;
        assert!(reads.is_empty(), "a non-weapon opens no graph documents");
        assert!(
            other.player_state.is_none(),
            "Player was outside this scope"
        );
        assert!(
            matches!(other.availability, DatasetAvailability::Absent),
            "no weapon"
        );
        let cancel = CancelToken::default();
        let mut visited = 0;
        let result = values.visit_weapon_animation_candidates(
            CatalogRecordSelection::All,
            Some(&cancel),
            |_| {
                visited += 1;
                cancel.cancel();
                Ok::<_, CatalogError>(())
            },
        );
        assert!(
            matches!(result, Err(CatalogError::Cancelled)),
            "no summary after cancellation"
        );
        assert_eq!(visited, 1, "stop before the next option");
        let result = values.with_player_weapon_animation_sources(Some(&cancel), |_| ());
        assert!(
            matches!(result, Err(CatalogError::Cancelled)),
            "pre-cancelled graph"
        );
        let result = values.visit_weapon_animation_candidates(
            CatalogRecordSelection::All,
            None,
            |_| -> TestResult { Err("reject staged candidate".into()) },
        );
        let Err(error) = result else {
            return Err("callback failure must stop the visit".into());
        };
        assert_eq!(
            error.to_string(),
            "reject staged candidate",
            "original visitor error"
        );
        Ok(())
    })
}
