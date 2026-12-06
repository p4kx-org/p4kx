// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};
use std::time::UNIX_EPOCH;

use p4kx_export::CatalogOptions;
use p4kx_export::catalog_queries::equipment::paints::{
    PaintCompatibilitySnapshot, PaintCompatibilityStatus, PaintSelection,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{
    Archive, DataForge, DataForgeEntry, FieldPath, InputScope, SourceUseRole, Step,
};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestPort, entity_schema,
};
use serde_json::Value;

use super::super::PAINTS;
use super::{Route, TestResult};

#[path = "../fixtures/owned_value_location.rs"]
mod owned_value_location;

use owned_value_location::value_location;

const PAINT: u128 = 0x1166_5401;
const SHIP: u128 = 0x1166_5402;

pub(super) fn read() -> TestResult<Route> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database().build()))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let source = DataForgeEntry::read(&archive)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &source,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let snapshot = session.read_paint_compatibility(PaintSelection::RecordIndex(0), None)?;
    verify_scope(&snapshot);

    let row = snapshot
        .row
        .as_ref()
        .ok_or("the physically selected Paint")?;
    assert_eq!(
        row.item_guid(),
        "00000000-0000-0000-0000-000011665401".parse()?,
        "the row names the queried Paint"
    );
    assert!(
        row.ship_guids()
            .eq(["00000000-0000-0000-0000-000011665402".parse()?]),
        "the original Ship Record port contributes the sole fitting Ship"
    );
    let catalog = FixtureCatalogs::build(&archive, &source, CatalogOptions::new(UNIX_EPOCH))?;
    verify_inputs(&snapshot, &source.open()?, &catalog)?;
    let link = row
        .ship_guid_origins()
        .get(&FieldPath::parse("/shipGuids/0")?)
        .ok_or("the sole compatible Ship has typed original evidence")?;
    assert!(
        link.source_set_complete() && link.source_uses_refs().is_empty(),
        "the complete typed matching Ship carries only its marker",
    );

    let rows = catalog
        .markers
        .get("paints")
        .and_then(Value::as_array)
        .ok_or("canonical Normal Paint array")?;
    assert_eq!(
        rows.as_slice(),
        &[serde_json::to_value(row)?],
        "the scoped row and the complete Normal export agree"
    );
    verify_visitor(&session, rows)?;

    Route::queried_value(
        PAINTS,
        row,
        "fleet cold verified on LIVE 13220821 and PTU 13284307. Complete Normal parity and isolated peaks on the paired release Builds remain open",
    )
}

fn verify_scope(snapshot: &PaintCompatibilitySnapshot) {
    assert_marker_inventory(&snapshot.source_inventory);
    assert_eq!(
        snapshot.status,
        PaintCompatibilityStatus::Found,
        "the selected Paint and all inputs were read"
    );
    assert_eq!(snapshot.paint_record_indices, [0], "physical Paint owner");
    assert_eq!(snapshot.ship_record_indices, [1], "physical matching Ship");
}

fn verify_visitor(session: &CatalogQuerySession<'_>, rows: &[Value]) -> TestResult {
    let mut visited = Vec::new();
    let summary =
        session.visit_paint_compatibility(CatalogRecordSelection::All, None, |owner| {
            assert_eq!(
                owner.record_index(),
                0,
                "the visit yields the same physical Paint"
            );
            assert!(
                owner.ship_record_indices().eq([1]),
                "the visit yields the same physical Ship"
            );
            visited.push(serde_json::to_value(owner.paint())?);
            Ok::<(), Box<dyn std::error::Error>>(())
        })?;
    assert!(
        summary.is_complete(),
        "the fixture's fleet has complete inputs"
    );
    assert_eq!(visited.as_slice(), rows, "the public visit matches Normal");
    Ok(())
}

fn verify_inputs(
    snapshot: &PaintCompatibilitySnapshot,
    forge: &DataForge<'_>,
    catalog: &FixtureCatalogs,
) -> TestResult {
    let compatibility = snapshot
        .compatibility_inputs
        .as_ref()
        .ok_or("the compatibility source scope")?;
    assert!(
        snapshot.paint_inputs.source_set_complete() && compatibility.source_set_complete(),
        "the Paint owner and matching inputs have complete source sets"
    );
    let ship_required_tags = value_location(forge, 1, |steps| {
        matches!(
            steps,
            [
                Step::Field("Components"),
                Step::Element(_),
                Step::Field("Ports"),
                Step::Element(_),
                Step::Field("RequiredPortTags"),
            ]
        )
    })?;
    let paint_tags = value_location(forge, 0, |steps| {
        matches!(
            steps,
            [
                Step::Field("Components"),
                Step::Element(_),
                Step::Field("AttachDef"),
                Step::Field("Tags"),
            ]
        )
    })?;
    let link_inputs = catalog.contributors("/paints/0/fieldOrigins/~1shipGuids~10")?;
    catalog.assert_row_sources("/paints/0")?;
    assert!(
        link_inputs.iter().any(|used| {
            used.location() == &ship_required_tags
                && used.scope() == InputScope::Payload
                && used.role() == SourceUseRole::Selector
        }),
        "the selected Ship port cites the exact original required tags"
    );
    assert!(
        link_inputs.iter().any(|used| {
            used.location() == &paint_tags
                && used.scope() == InputScope::Payload
                && used.role() == SourceUseRole::Payload
        }),
        "the selected Paint cites the exact original Attachment tags"
    );
    Ok(())
}

fn database() -> DataForgeBuilder {
    const TAG: &str = "FixturePaintOffer";
    let paint = TestEntity::new(
        PAINT,
        "FixturePaint",
        "libs/foundry/records/entities/scitem/ships/paints/fixture_paint.xml",
    )
    .attach_type("Paints")
    .tags(TAG)
    .record();
    let ship = TestEntity::new(
        SHIP,
        "FixturePaintShip",
        "libs/foundry/records/entities/spaceships/fixture_paint_ship.xml",
    )
    .vehicle("", "")
    .port(
        TestPort::new("hardpoint_paint")
            .item_type::<&str>("Paints", [])
            .tags("", TAG),
    )
    .record();
    entity_schema(DataForgeBuilder::new().version(8))
        .record(paint)
        .record(ship)
}
