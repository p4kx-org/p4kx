// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_extraction::{
    Archive, CancelToken, FieldOrigin, FieldPath, SourceInventory, SourceLocation, SourceUseRole,
};
use p4kx_testkit::TestEntity;
use serde_json::Value;

use super::{ATLS_RECORD, PAINT_RECORD, TestResult, check_marker_inventory, driver, open_archive};
use crate::catalog_queries::equipment::paints::{PaintCompatibilityRow, PaintSelection};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    ParsedCatalogQueries,
};
use crate::{CatalogError, CatalogOptions, Playability, build_catalog};

const ALIAS_PAINT_RECORD: u32 = 9;

#[test]
fn ship_index_values_require_a_readable_exosuit_driver() -> TestResult {
    for (seat, expected) in [
        (driver(), Some(Playability::Player)),
        (driver().with_instance_index(u16::MAX), None),
    ] {
        let scratch = tempfile::tempdir()?;
        let archive = open_archive(scratch.path(), seat, None)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let actor = CatalogRecordSelection::RecordIndex(ATLS_RECORD);
        let checked = parsed.with_ship_index(actor, None, |ships| {
            assert_eq!(ships.rows().len(), 1, "checked Actor");
            ships.rows()[0].playability().value().copied()
        })?;
        assert_eq!(checked, expected, "driver admission");
        parsed.values_only().with_ship_index(actor, None, |ships| {
            assert_eq!(ships.rows.len(), 1, "preview Actor");
            assert_eq!(ships.rows[0].playability, checked, "same driver decision");
        })?;
    }
    Ok(())
}

#[test]
fn marker_fleet_visits_match_the_full_catalogs_physical_paint_and_ship_links() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let unmatched_alias = TestEntity::new(
        1,
        "fixture_paint_alias",
        "libs/foundry/records/entities/scitem/ships/paints/fixture_paint_alias.xml",
    )
    .attach_type("Paints")
    .tags("Unrelated")
    .record();
    let archive = open_archive(scratch.path(), driver(), Some(unmatched_alias))?;
    let options = CatalogOptions::new(UNIX_EPOCH);
    let marker = build_catalog(&archive, &options)?;
    let canonical: Value = serde_json::from_slice(marker.json())?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let rows = canonical
        .pointer("/catalog/paints")
        .ok_or("Normal marker Paint table")?;
    let captures = check_visited_paints(&parsed, rows)?;
    check_full_paints(&archive, &parsed, &captures)
}

fn check_visited_paints(
    parsed: &ParsedCatalogQueries<'_>,
    expected: &Value,
) -> TestResult<CapturedRows> {
    let mut captures = CapturedRows::default();
    let summary = parsed
        .visit_paint_compatibility(CatalogRecordSelection::All, None, |row| captures.add(&row))?;
    assert!(matches!(
        summary.availability,
        DatasetAvailability::Available
    ));
    assert!(
        summary.is_complete(),
        "both rows use the same complete fleet"
    );
    assert_eq!(summary.row_count, 2, "both physical Paints were visited");
    assert_eq!(
        captures.owners,
        [PAINT_RECORD, ALIAS_PAINT_RECORD],
        "equal GUIDs retain both physical Paint rows in producer order"
    );
    assert_eq!(
        Some(&captures.wire),
        expected.as_array(),
        "the visitor matches every ordered Paint, link, and field origin from Normal"
    );
    check_marker_inventory(&summary.source_inventory);
    let mut aliases = Vec::new();
    let guid = "00000000-0000-0000-0000-000000000001".parse()?;
    let selected =
        parsed.visit_paint_compatibility(CatalogRecordSelection::Guid(guid), None, |row| {
            aliases.push(row.record_index());
            Ok::<(), CatalogError>(())
        })?;
    assert!(
        selected.is_complete(),
        "the GUID subset has complete inputs"
    );
    assert_eq!(
        aliases, captures.owners,
        "the GUID subset retains both aliases"
    );
    let absent = parsed.visit_paint_compatibility(
        CatalogRecordSelection::RecordIndex(u32::MAX),
        None,
        |_| -> TestResult { Err("an absent Paint cannot invoke the visitor".into()) },
    )?;
    assert!(matches!(absent.availability, DatasetAvailability::Absent));
    assert!(
        absent.is_complete(),
        "the original Record count proves absence"
    );
    assert_eq!(absent.row_count, 0);
    assert!(
        absent.ship_records.is_none(),
        "an absent Paint needs no fleet"
    );
    check_cancelled_visit(parsed);
    Ok(captures)
}

#[derive(Default)]
struct CapturedRows {
    owners: Vec<u32>,
    wire: Vec<Value>,
}

impl CapturedRows {
    fn add(&mut self, row: &PaintCompatibilityRow<'_>) -> TestResult {
        let index = row.record_index();
        let ships = row.ship_record_indices();
        let paint = row.paint();
        let expected = physical_ships(index)?;
        assert!(
            ships.eq(expected.iter().copied()),
            "the exact Ship alias order"
        );
        self.owners.push(index);
        self.wire.push(serde_json::to_value(paint)?);
        check_marker_origin(paint.item_guid_origin());
        for ordinal in 0..expected.len() {
            let path = FieldPath::parse(&format!("/shipGuids/{ordinal}"))?;
            let origin = paint
                .ship_guid_origins()
                .get(&path)
                .ok_or("the projected link has no addressed source evidence")?;
            check_marker_origin(origin);
        }
        Ok(())
    }
}

fn physical_ships(paint: u32) -> TestResult<&'static [u32]> {
    match paint {
        PAINT_RECORD => Ok(&[1, 2, ATLS_RECORD]),
        ALIAS_PAINT_RECORD => Ok(&[]),
        _ => Err("unexpected physical Paint owner".into()),
    }
}

fn check_marker_origin(origin: &FieldOrigin) {
    assert!(
        origin.source_set_complete(),
        "the clear Paint fixture has complete source data"
    );
    assert_eq!(
        origin.contains_encrypted_source(),
        Some(false),
        "physical input is clear"
    );
    assert!(
        origin.source_uses_refs().is_empty(),
        "the public fleet exposes the encryption marker"
    );
}

fn check_full_paints(
    archive: &Archive,
    parsed: &ParsedCatalogQueries<'_>,
    captured: &CapturedRows,
) -> TestResult {
    let options = CatalogOptions::new(UNIX_EPOCH);
    let catalog = build_catalog(archive, options.with_full_provenance())?;
    let document: Value = serde_json::from_slice(catalog.json())?;
    let rows = document["paints"]
        .as_array()
        .ok_or("Full producer Paint rows")?;
    assert_eq!(
        rows.len(),
        captured.owners.len(),
        "both Paint GUID aliases appear"
    );
    let inventory = catalog.summary().source_inventory();
    for (position, &owner) in captured.owners.iter().enumerate() {
        let exact = parsed.paint_source_witness(PaintSelection::RecordIndex(owner))?;
        let row = exact.row.as_ref().ok_or("the exact physical Paint row")?;
        let expected = &rows[position];
        assert_eq!(
            &serde_json::to_value(row)?,
            expected,
            "the independent Full producer emits the identical original Paint row"
        );
        let marker = &captured.wire[position];
        for field in ["itemGuid", "shipGuids"] {
            assert_eq!(
                expected[field], marker[field],
                "same {field} and order across profiles"
            );
        }
        assert_eq!(
            exact.ship_record_indices,
            physical_ships(owner)?,
            "both profiles choose identical physical Ship owners"
        );
        check_original_header(
            inventory,
            &exact.source_inventory,
            row.item_guid_origin(),
            owner,
        )?;
        for (ordinal, &ship) in exact.ship_record_indices.iter().enumerate() {
            let path = FieldPath::parse(&format!("/shipGuids/{ordinal}"))?;
            let origin = row
                .ship_guid_origins()
                .get(&path)
                .ok_or("the original physical ship link")?;
            check_original_header(inventory, &exact.source_inventory, origin, ship)?;
        }
    }
    Ok(())
}

fn check_original_header(
    producer: &SourceInventory,
    original: &SourceInventory,
    origin: &FieldOrigin,
    record: u32,
) -> TestResult {
    assert!(
        origin.source_set_complete(),
        "complete physical header for {record}"
    );
    assert_eq!(
        origin.contains_encrypted_source(),
        Some(false),
        "clear record {record}"
    );
    let selected = original.select_uses(origin.source_uses_refs())?;
    for used in selected.iter_uses() {
        let published = producer
            .iter_uses()
            .find(|candidate| candidate.id() == used.id())
            .ok_or("the Full producer omits a Paint field observation")?;
        assert_eq!(
            published, used,
            "the Full producer resolves the same original coordinate for physical Record {record}"
        );
    }
    let headers = selected.iter_uses().filter(|used| {
        used.role() == SourceUseRole::Payload && matches!(used.location(), SourceLocation::Subresource { namespace, indices, field }
            if namespace == "dataforgeRecordHeader" && indices.as_slice() == [u64::from(record)] && field == "guid")
    }).count();
    assert_eq!(
        headers, 1,
        "the Full catalog's single original GUID header for physical Record {record}"
    );
    Ok(())
}

fn check_cancelled_visit(parsed: &ParsedCatalogQueries<'_>) {
    let cancel = CancelToken::new();
    let mut visited = Vec::new();
    let stopped =
        parsed.visit_paint_compatibility(CatalogRecordSelection::All, Some(&cancel), |row| {
            visited.push(row.record_index());
            cancel.cancel();
            Ok::<(), CatalogError>(())
        });
    assert!(
        matches!(stopped, Err(CatalogError::Cancelled)),
        "the batch is provisional"
    );
    assert_eq!(
        visited,
        [PAINT_RECORD],
        "no further Paint callback runs after cancellation"
    );
}
