// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::tags::{EntityTagSnapshot, with_entity_tags};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordReference, CatalogRecordSelection,
    DatasetAvailability,
};
use p4kx_export::{CatalogError, CatalogPublicationMode};
use p4kx_extraction::{
    CancelToken, DataForgeEntry, EvidenceStatus, InputScope, SourceUseRole, SourceValueState,
    SourcedValue,
};
use p4kx_testkit::TestValue;
use serde_json::json;

use crate::catalog_tags_fixture as fixture;
use crate::commodity_v3_fixture::{self as archive_fixture, DcbOrigin, TestResult};
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};
use crate::sdk_marker_values;

const TABLE: &str = "/declarations/entityTags";
const ITEM_RECORD: u32 = 5;
const ALIAS_RECORD: u32 = 7;
const TAG_RECORD: u32 = 0;

#[test]
fn entity_tag_sdk_matches_catalog_rows_and_original_occurrence_evidence() -> TestResult {
    let (_directory, archive) = archive_fixture::open(&fixture::entities(), DcbOrigin::Encrypted)?;
    let entry = DataForgeEntry::read(&archive)?;
    let mut options = archive_fixture::options();
    options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    let catalog = FixtureCatalogs::build(&archive, &entry, options)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    session.with_entity_tags(CatalogRecordSelection::All, None, |snapshot| {
        assert_eq!(
            Some(&json!({"availability": snapshot.availability, "rows": snapshot.rows})),
            catalog.markers.pointer(TABLE),
            "SDK and staged marker Catalog preserve the same canonical rows and references"
        );
        assert_marker_inventory(&snapshot.source_inventory);
        let (position, item) = snapshot
            .rows
            .iter()
            .enumerate()
            .find(|(_, row)| row.source().record_index().value() == Some(&ITEM_RECORD))
            .ok_or("declared physical Entity")?;
        verify_occurrences(item.tags().value().ok_or("authored tag array")?)?;
        verify_producer_occurrence_sources(&catalog, position)
    })?
}

fn verify_occurrences(tags: &[SourcedValue<CatalogRecordReference>]) -> TestResult {
    let [first, repeated, last] = tags else {
        return Err("three physical tag array elements".into());
    };
    for (cell, index) in [(first, 1), (repeated, 1), (last, 2)] {
        let reference = cell.value().ok_or("original tag reference")?;
        assert_eq!(
            reference.target_record_index().value(),
            Some(&index),
            "each authored occurrence preserves the resolved physical Tag header"
        );
        let origin = cell.origin();
        assert_eq!(
            origin.contains_encrypted_source(),
            Some(true),
            "each original array occurrence came from encrypted DataForge"
        );
        assert!(
            origin.source_set_complete(),
            "the occurrence has complete source evidence"
        );
        assert_eq!(
            origin.source_uses_refs().len(),
            0,
            "authored SDK tag slots carry the marker without source-use identifiers"
        );
    }
    Ok(())
}

fn verify_producer_occurrence_sources(catalog: &FixtureCatalogs, position: usize) -> TestResult {
    let row = format!("{TABLE}/rows/{position}");
    catalog.assert_row_sources(&row)?;
    let payload = |index| -> TestResult<_> {
        catalog
            .contributors(&format!("{row}/tags/value/{index}"))?
            .into_iter()
            .find(|used| {
                used.scope() == InputScope::Payload && used.role() == SourceUseRole::Payload
            })
            .ok_or_else(|| "the Full Catalog occurrence lacks the original Entity payload".into())
    };
    assert_ne!(
        payload(0)?.location(),
        payload(1)?.location(),
        "repeated GUIDs retain distinct locations in the original array"
    );
    payload(2)?;
    Ok(())
}

#[test]
fn entity_tag_sdk_keeps_aliases_and_selects_the_physical_owner() -> TestResult {
    let database = fixture::entities().record(fixture::entity(
        fixture::ITEM,
        "Alias",
        "scitem/ships/powerplant/alias",
        Some(TestValue::Array(vec![
            TestValue::Null,
            TestValue::Reference(fixture::ROOT),
        ])),
    ));
    let (_directory, archive) = archive_fixture::open(&database, DcbOrigin::Plain)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let guid = forge
        .record(ITEM_RECORD)
        .ok_or("original Entity owner")?
        .guid();
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    for (selector, expected_indices) in [
        (
            CatalogRecordSelection::Guid(guid),
            [ITEM_RECORD, ALIAS_RECORD].as_slice(),
        ),
        (
            CatalogRecordSelection::RecordIndex(ALIAS_RECORD),
            [ALIAS_RECORD].as_slice(),
        ),
        (
            CatalogRecordSelection::RecordIndex(TAG_RECORD),
            [].as_slice(),
        ),
    ] {
        parsed.with_entity_tags(selector, None, |snapshot| {
            assert!(
                matches!(snapshot.availability, DatasetAvailability::Available),
                "family availability follows the source declaration"
            );
            assert_eq!(
                selected_positions(&snapshot)?,
                expected_indices,
                "only admitted physical Entity Records"
            );
            Ok::<_, Box<dyn std::error::Error>>(())
        })??;
    }
    parsed.with_entity_tags(
        CatalogRecordSelection::RecordIndex(ALIAS_RECORD),
        None,
        |snapshot| verify_alias_tags(&snapshot),
    )?
}

fn verify_alias_tags(snapshot: &EntityTagSnapshot<'_>) -> TestResult {
    let [row] = snapshot.rows.as_slice() else {
        return Err("one exact physical alias".into());
    };
    let Some([empty, root]) = row.tags().value().map(Vec::as_slice) else {
        return Err("one null and one authored tag array slot".into());
    };
    assert_eq!(
        empty.state(),
        SourceValueState::Null,
        "the source null keeps its ordinal"
    );
    assert_eq!(
        root.value()
            .and_then(|tag| tag.target_record_index().value()),
        Some(&TAG_RECORD),
        "the physical alias retains its own array"
    );
    Ok(())
}

fn selected_positions(snapshot: &EntityTagSnapshot<'_>) -> TestResult<Vec<u32>> {
    snapshot
        .rows
        .iter()
        .map(|row| {
            row.source()
                .record_index()
                .value()
                .copied()
                .ok_or_else(|| "original Entity Record index".into())
        })
        .collect()
}

#[test]
fn entity_tag_sdk_cancellation_does_not_publish_a_snapshot() -> TestResult {
    let (_directory, archive) = archive_fixture::open(&fixture::entities(), DcbOrigin::Plain)?;
    let token = CancelToken::new();
    token.cancel();
    let result = with_entity_tags(&archive, CatalogRecordSelection::All, Some(&token), |_| ());
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "cancellation interrupts the query"
    );
    Ok(())
}

#[test]
fn entity_tag_values_keep_repeated_references_empty_arrays_and_physical_selection() -> TestResult {
    let (_directory, archive) = archive_fixture::open(&fixture::entities(), DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    for selection in [
        CatalogRecordSelection::All,
        CatalogRecordSelection::RecordIndex(ITEM_RECORD),
        CatalogRecordSelection::RecordIndex(TAG_RECORD),
    ] {
        parsed
            .values_only()
            .with_entity_tags(selection, None, |values| -> TestResult {
                assert!(
                    matches!(values.evidence, EvidenceStatus::Unassessed),
                    "explicit opt-in"
                );
                parsed.with_entity_tags(selection, None, |checked| {
                    assert_eq!(values.build, checked.build, "Archive build");
                    assert_eq!(
                        json!(values.availability),
                        json!(checked.availability),
                        "family"
                    );
                    assert_eq!(
                        values.selection.unreadable_headers, checked.coverage.unreadable_headers,
                        "headers"
                    );
                    assert_eq!(
                        values.selection.unreadable_bodies, checked.coverage.unreadable_bodies,
                        "bodies"
                    );
                    assert_eq!(
                        values.selection.skipped_leftovers, checked.coverage.skipped_leftovers,
                        "leftovers"
                    );
                    sdk_marker_values::check(&checked.rows, &values.rows)
                })?
            })??;
    }
    Ok(())
}
