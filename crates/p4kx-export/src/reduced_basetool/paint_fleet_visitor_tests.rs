// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_extraction::{
    Archive, CancelToken, FieldOrigin, FieldPath, ProvenanceMode, SourceInventory, SourceLocation,
    SourceUseRole,
};
use p4kx_testkit::TestEntity;
use serde_json::Value;

use super::{ATLS_RECORD, PAINT_RECORD, TestResult, driver, open_archive};
use crate::catalog_queries::equipment::paints::PaintCompatibilityRow;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    ParsedCatalogQueries,
};
use crate::{CatalogError, CatalogOptions, build_catalog};

const ALIAS_PAINT_RECORD: u32 = 9;

#[test]
fn one_observed_fleet_visits_physical_paints_with_canonical_link_sources() -> TestResult {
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
    for (mode, table) in [
        (ProvenanceMode::MarkersOnly, "/catalog/paints"),
        (ProvenanceMode::Full, "/paints"),
    ] {
        let options = CatalogOptions::new(UNIX_EPOCH);
        let canonical = build_catalog(&archive, options.with_provenance_mode(mode))?;
        let expected: Value = serde_json::from_slice(canonical.json())?;
        let rows = expected
            .pointer(table)
            .ok_or("the Normal producer needs its Paint array")?;
        check_visited_paints(&archive, mode, rows)?;
    }
    Ok(())
}

fn check_visited_paints(archive: &Archive, mode: ProvenanceMode, expected: &Value) -> TestResult {
    let session =
        CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?
            .with_provenance_mode(mode);
    let parsed = session.parsed(None)?;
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
        Value::Array(captures.wire),
        *expected,
        "the visitor matches every ordered Paint, link, and field origin from Normal"
    );
    check_captured_origins(&summary.source_inventory, mode, &captures.origins)?;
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
    check_cancelled_visit(&parsed);
    Ok(())
}

#[derive(Default)]
struct CapturedRows {
    owners: Vec<u32>,
    wire: Vec<Value>,
    origins: Vec<(u32, FieldOrigin)>,
}

impl CapturedRows {
    fn add(&mut self, row: &PaintCompatibilityRow<'_>) -> TestResult {
        let index = row.record_index();
        let ships = row.ship_record_indices();
        let paint = row.paint();
        let expected: &[u32] = if index == PAINT_RECORD {
            &[1, 2, ATLS_RECORD]
        } else {
            &[]
        };
        assert!(
            ships.eq(expected.iter().copied()),
            "the exact Ship alias order"
        );
        self.owners.push(index);
        self.wire.push(serde_json::to_value(paint)?);
        self.origins.push((index, paint.item_guid_origin().clone()));
        for (ordinal, &ship) in expected.iter().enumerate() {
            let path = FieldPath::parse(&format!("/shipGuids/{ordinal}"))?;
            let origin = paint
                .ship_guid_origins()
                .get(&path)
                .ok_or("the projected link has no addressed source evidence")?;
            self.origins.push((ship, origin.clone()));
        }
        Ok(())
    }
}

fn check_captured_origins(
    inventory: &SourceInventory,
    mode: ProvenanceMode,
    origins: &[(u32, FieldOrigin)],
) -> TestResult {
    for (record, origin) in origins {
        assert!(
            origin.source_set_complete(),
            "the origin for Record {record}"
        );
        assert_eq!(
            origin.contains_encrypted_source(),
            Some(false),
            "clear Record {record}"
        );
        let selected = inventory.select_uses(origin.source_uses_refs())?;
        if mode == ProvenanceMode::MarkersOnly {
            assert_eq!(
                selected.iter_uses().len(),
                0,
                "marker-only origin for Record {record}"
            );
            continue;
        }
        let header_uses = selected.iter_uses().filter(|used| {
            used.role() == SourceUseRole::Payload
                && matches!(used.location(), SourceLocation::Subresource { namespace, indices, field }
                    if namespace == "dataforgeRecordHeader" && indices.as_slice() == [u64::from(*record)] && field == "guid")
        });
        assert_eq!(
            header_uses.count(),
            1,
            "the physical GUID for Record {record}"
        );
    }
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
