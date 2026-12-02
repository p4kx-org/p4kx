// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::equipment::{Item, visit_items, visit_items_from};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    ParsedCatalogQueries, ProvenanceMode,
};
use p4kx_extraction::{Archive, CancelToken, DataForgeEntry, SourceValueState};
use serde_json::Value;

use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::variants_fixture::item_rank as fixture;

#[test]
fn canonical_item_visit_matches_rows_variants_source_closure_and_physical_order() -> TestResult {
    for origin in [DcbOrigin::Plain, DcbOrigin::Encrypted, DcbOrigin::Unknown] {
        let (_dir, archive) = common::open(&fixture::database(), origin)?;
        let entry = DataForgeEntry::read(&archive)?;
        let base_guid = entry
            .open()?
            .record(fixture::BASE_RECORD_INDEX)
            .ok_or("base")?
            .guid();
        for mode in [ProvenanceMode::MarkersOnly, ProvenanceMode::Full] {
            let session = CatalogQuerySession::from_entry(
                &archive,
                &entry,
                CatalogLanguageSelection::AllAvailable,
                None,
            )?
            .with_provenance_mode(mode);
            let parsed = session.parsed(None)?;
            compare(&parsed, CatalogRecordSelection::All, &[1, 2, 4, 3, 0])?;
            compare(&parsed, CatalogRecordSelection::Guid(base_guid), &[1, 2, 4])?;
            compare(
                &parsed,
                CatalogRecordSelection::RecordIndex(fixture::SELECTED_RECORD_INDEX),
                &[3],
            )?;
            compare(&parsed, CatalogRecordSelection::RecordIndex(u32::MAX), &[])?;
        }
    }
    Ok(())
}

fn compare(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
    expected_order: &[u32],
) -> TestResult {
    let (rows, provenance, coverage, notes) =
        parsed.with_items(selection, None, |snapshot| -> TestResult<_> {
            Ok((
                serde_json::to_value(snapshot.rows())?,
                serde_json::to_value(snapshot.provenance())?,
                snapshot.coverage().clone(),
                snapshot.localization_notes().to_vec(),
            ))
        })??;
    let mut order = Vec::new();
    let mut actual_rows = Vec::new();
    let summary = parsed.visit_items(selection, None, |index, row| -> TestResult {
        check_empty_fleet(row)?;
        order.push(index);
        actual_rows.push(serde_json::to_value(row)?);
        Ok(())
    })?;
    assert_eq!(
        order, expected_order,
        "every admitted physical alias is visited in canonical order"
    );
    assert_eq!(
        summary.row_count,
        expected_order.len(),
        "coverage counts only delivered rows"
    );
    assert_eq!(
        Value::Array(actual_rows),
        rows,
        "streamed canonical rows with variant targets"
    );
    assert_eq!(
        serde_json::to_value(summary.provenance)?,
        provenance,
        "terminal origin and shared sets"
    );
    assert_eq!(
        summary.localization_notes, notes,
        "classification source parsing notes are preserved"
    );
    assert_eq!(
        summary.coverage, coverage,
        "the owner and field coverage is preserved"
    );
    assert!(
        matches!(summary.availability, DatasetAvailability::Available),
        "the authored family exists"
    );
    Ok(())
}

fn check_empty_fleet(row: &Item<'_>) -> TestResult {
    let mounts = row.default_mount_editability();
    let value = mounts.value().ok_or("archive has no vehicle sources")?;
    assert_eq!(
        mounts.state(),
        SourceValueState::Present,
        "a proven empty physical fleet yields known zero counts"
    );
    assert_eq!(
        value.vehicle_record_count, 0,
        "verified empty vehicle fleet"
    );
    assert!(
        value.by_vehicle.is_empty(),
        "no vehicle contributes an occurrence"
    );
    Ok(())
}

#[test]
fn canonical_item_visit_keeps_unsurveyed_vehicle_mounts_unreadable() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = Archive::open_with_key(
        crate::loadouts_fixture::write_archive(dir.path())?,
        Some(p4kx_testkit::test_key()),
    )?;
    let guid = crate::loadouts_support::guid(crate::loadouts_fixture::TURRET).parse()?;
    for mode in [ProvenanceMode::MarkersOnly, ProvenanceMode::Full] {
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?
                .with_provenance_mode(mode);
        for selection in [
            CatalogRecordSelection::Guid(guid),
            CatalogRecordSelection::All,
        ] {
            let summary = session.visit_items(selection, None, |_, row| -> TestResult {
                let mounts = row.default_mount_editability();
                assert_eq!(
                    mounts.state(),
                    SourceValueState::Unreadable,
                    "a vehicle exists outside this item-only query"
                );
                assert!(
                    mounts.value().is_none(),
                    "item-only scope did not resolve vehicle loadouts"
                );
                assert!(
                    !mounts.origin().source_set_complete(),
                    "the vehicle evidence is incomplete"
                );
                Ok(())
            })?;
            assert!(
                summary.row_count > 0,
                "the selected mounted turret is represented"
            );
        }
    }
    Ok(())
}

#[test]
fn canonical_item_visit_propagates_callback_and_source_failures() -> TestResult {
    let (_dir, archive) = common::open(&fixture::database(), DcbOrigin::Plain)?;
    let selection = CatalogRecordSelection::All;
    let mut visited = Vec::new();
    let stopped = visit_items(&archive, selection, None, |index, _row| {
        visited.push(index);
        Err(CatalogError::Cancelled)
    });
    assert!(
        matches!(stopped, Err(CatalogError::Cancelled)),
        "callback failures abort the visit"
    );
    assert_eq!(
        visited,
        [fixture::BASE_RECORD_INDEX],
        "the next owner is never projected"
    );
    let (_other_dir, other) = common::open(&fixture::database(), DcbOrigin::Encrypted)?;
    let foreign = DataForgeEntry::read(&other)?;
    let rejected = visit_items_from(
        &archive,
        &foreign,
        selection,
        None,
        |_, _| -> Result<(), CatalogError> { panic!("a foreign decoded Entry cannot supply rows") },
    );
    assert!(
        matches!(rejected, Err(CatalogError::SourceOriginMismatch)),
        "physical source binding is enforced"
    );
    let token = CancelToken::new();
    let mut callbacks = 0;
    let cancelled = visit_items(&archive, selection, Some(&token), |_, _| {
        callbacks += 1;
        token.cancel();
        Ok::<(), CatalogError>(())
    });
    assert!(
        matches!(cancelled, Err(CatalogError::Cancelled)),
        "cancellation is checked between owners"
    );
    assert_eq!(callbacks, 1, "no later callback runs after cancellation");
    Ok(())
}
