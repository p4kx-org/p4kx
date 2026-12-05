// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::equipment::ItemDefinitionSelection;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_export::{CatalogOptions, CatalogPublicationMode};
use p4kx_extraction::{
    Archive, DataForgeEntry, FieldOrigin, InputScope, SourceInventory, SourceLocation,
    SourceValueState,
};
use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntry};
use serde_json::Value;

use super::super::{
    ATTACHMENT_CONSTRAINTS, ITEM_BOUNDS, ITEM_DEFINITIONS, ITEM_PORTS, ITEMS, MANUFACTURERS,
};
use super::{Route, TestResult, fixtures};
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

#[path = "../it/catalog_item_alignment_fixture.rs"]
#[expect(
    dead_code,
    reason = "The integration tests exercise the other fixture layouts"
)]
mod alignment;
#[path = "../it/equipment_bounds_fixture.rs"]
mod bounds;
#[path = "sdk_item_port_localization.rs"]
mod port_localization;

const ALL: CatalogRecordSelection = CatalogRecordSelection::All;
const LANGUAGES: CatalogLanguageSelection = CatalogLanguageSelection::Selected(&[]);

pub(super) fn append_item_routes(routes: &mut Vec<Route>, archive: &Archive) -> TestResult<()> {
    routes.extend(read_item_rows_and_definitions(archive)?);
    routes.extend(read()?);
    routes.extend(super::item_durability::read()?);
    routes.extend(super::item_recovery::read()?);
    routes.push(super::loadout::read()?);
    Ok(())
}

fn read_item_rows_and_definitions(archive: &Archive) -> TestResult<[Route; 3]> {
    const REMAINING: &str =
        "typed definitions and synthetic producer parity available; installed producer parity open";
    let entry = DataForgeEntry::read(archive)?;
    let catalog = catalog(archive, &entry, CatalogPublicationMode::DiagnosticPartial)?;
    let session = CatalogQuerySession::from_entry(
        archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?;
    let parsed = session.parsed(None)?;
    let selection = CatalogRecordSelection::All;
    let item = item_root(&parsed)?;
    let visited = visited_definitions(&parsed)?;
    Ok([
        item,
        parsed.with_item_definitions(selection, None, |snapshot| {
            assert_marker_inventory(snapshot.source_inventory());
            let expected = catalog
                .markers
                .pointer("/definitions/items/rows")
                .ok_or("all canonical Item definitions")?;
            assert_eq!(
                serde_json::to_value(snapshot.rows())?,
                *expected,
                "definition query preserves canonical GUID and physical tie order"
            );
            assert_eq!(
                visited.len(),
                snapshot.rows().len(),
                "every emitted definition has one visited owner"
            );
            for (position, row) in snapshot.rows().iter().enumerate() {
                let index = row
                    .source()
                    .record_index()
                    .value()
                    .ok_or("actual definition owner")?;
                assert_eq!(
                    visited.get(index),
                    Some(&serde_json::to_value(row)?),
                    "visitor preserves the complete row for physical owner {index}"
                );
                catalog.assert_row_sources(&format!(
                    "{ITEM_DEFINITIONS}/rows/{position}/recordIndex"
                ))?;
            }
            Route::queried_rows(ITEM_DEFINITIONS, snapshot.rows(), REMAINING)
        })??,
        parsed.with_manufacturers(selection, None, |snapshot| {
            Route::queried_rows(MANUFACTURERS, &snapshot.rows, None)
        })??,
    ])
}

fn visited_definitions(parsed: &ParsedCatalogQueries<'_>) -> TestResult<BTreeMap<u32, Value>> {
    let mut rows = BTreeMap::new();
    let completion = parsed.visit_item_definitions(
        ItemDefinitionSelection::Records(ALL),
        None,
        |owner, snapshot| -> TestResult {
            assert_marker_inventory(snapshot.source_inventory());
            for row in snapshot.rows() {
                assert_eq!(
                    row.source().record_index().value(),
                    Some(&owner),
                    "the callback retains the current physical owner"
                );
                if rows.insert(owner, serde_json::to_value(row)?).is_some() {
                    return Err("duplicate physical Item definition delivered by visitor".into());
                }
            }
            Ok(())
        },
    )?;
    assert_eq!(
        completion.row_count(),
        rows.len(),
        "visitor terminal row count"
    );
    Ok(rows)
}

fn item_root(parsed: &ParsedCatalogQueries<'_>) -> TestResult<Route> {
    let selection = CatalogRecordSelection::RecordIndex(fixtures::TOOL_RECORD_INDEX);
    let visited = visited_fixture_item(parsed, selection)?;
    parsed.with_items(selection, None, |snapshot| {
        assert_eq!(
            serde_json::to_value(snapshot.rows())?,
            visited,
            "the visitor delivers the complete canonical Item witness"
        );
        let [item] = snapshot.rows() else {
            return Err("the Item witness returns one physical row".into());
        };
        let header = item.source().source();
        assert_eq!(
            header.record_index().value(),
            Some(&fixtures::TOOL_RECORD_INDEX),
            "the Item SDK uses the requested original Record index"
        );
        assert_eq!(
            header.class_name().value(),
            Some(&"FixtureTool"),
            "the fixture index identifies the expected Item"
        );
        assert_eq!(
            item.variant_of().state(),
            SourceValueState::Absent,
            "the attach-only fixture has no structurally comparable variant group"
        );
        assert!(
            item.variant_of().origin().source_set_complete()
                && snapshot.coverage().incomplete_fields.is_empty(),
            "the Item and its absent variant have complete source evidence"
        );
        assert_marker_inventory(snapshot.source_inventory());
        assert!(
            snapshot.provenance().variant_source_use_sets().is_empty(),
            "public Item results contain no proof cohorts"
        );
        Route::queried_rows(ITEMS, snapshot.rows(), None)
    })?
}

fn visited_fixture_item(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
) -> TestResult<Value> {
    let mut visited = Vec::new();
    let summary = parsed.visit_items(selection, None, |index, row| -> TestResult<()> {
        assert_eq!(
            index,
            fixtures::TOOL_RECORD_INDEX,
            "the visitor preserves the selected physical owner"
        );
        visited.push(serde_json::to_value(row)?);
        Ok(())
    })?;
    assert_eq!(summary.row_count, 1, "the selected Item is counted once");
    Ok(Value::Array(visited))
}

pub(super) fn read() -> TestResult<[Route; 3]> {
    let [ports, attachments] = alignment_routes()?;
    Ok([ports, attachments, bounds_route()?])
}

fn alignment_routes() -> TestResult<[Route; 2]> {
    let (_directory, archive) =
        encrypted_archive(&alignment::database(alignment::Layout::Complete))?;
    let entry = DataForgeEntry::read(&archive)?;
    let catalog = catalog(&archive, &entry, CatalogPublicationMode::Normal)?;
    let session = CatalogQuerySession::from_entry(&archive, &entry, LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let ports = read_ports(&parsed, &catalog)?;
    let attachments = parsed.with_attachment_constraints(ALL, None, |snapshot| {
        let expected = catalog
            .markers
            .pointer(ATTACHMENT_CONSTRAINTS)
            .ok_or("canonical attachment constraints")?;
        assert_eq!(
            &serde_json::json!({"availability": snapshot.availability(), "rows": snapshot.rows()}),
            expected,
            "complete attachment constraints including markers"
        );
        let row = snapshot
            .rows()
            .first()
            .ok_or("a physical attachment component")?;
        let definition = row
            .definition()
            .value()
            .ok_or("the original attachment definition")?;
        check_origin(
            &catalog,
            &format!("{ATTACHMENT_CONSTRAINTS}/rows/0/definition/value/attachAxesToAlign/label"),
            *row.owner_record_index()
                .value()
                .ok_or("physical owner index")?,
            definition.alignment_axis().origin(),
            snapshot.source_inventory(),
        )?;
        Route::queried_rows(ATTACHMENT_CONSTRAINTS, snapshot.rows(), None)
    })??;
    Ok([ports, attachments])
}

fn read_ports(parsed: &ParsedCatalogQueries<'_>, catalog: &FixtureCatalogs) -> TestResult<Route> {
    parsed.with_item_ports(ALL, None, |snapshot| {
        let canonical = catalog
            .markers
            .pointer(ITEM_PORTS)
            .ok_or("canonical port containers")?;
        assert_eq!(
            serde_json::to_value(snapshot.availability)?,
            canonical["availability"],
            "the same port declaration family is available"
        );
        assert_eq!(
            serde_json::to_value(&snapshot.rows)?,
            canonical["rows"],
            "all physical port and authored source cells match"
        );
        let first = snapshot.rows.first().ok_or("an original port container")?;
        let ports = first.ports().value().ok_or("the original port array")?;
        let port = ports
            .first()
            .and_then(|slot| slot.value())
            .ok_or("a physical port")?;
        check_origin(
            catalog,
            &format!("{ITEM_PORTS}/rows/0/ports/value/0/value/name"),
            *first
                .owner_record_index()
                .value()
                .ok_or("physical owner index")?,
            port.name().origin(),
            &snapshot.source_inventory,
        )?;
        Route::queried_rows(ITEM_PORTS, &snapshot.rows, None)
    })?
}

fn bounds_route() -> TestResult<Route> {
    let (_directory, archive) = encrypted_archive(&bounds::complete())?;
    let entry = DataForgeEntry::read(&archive)?;
    let catalog = catalog(&archive, &entry, CatalogPublicationMode::DiagnosticPartial)?;
    let session = CatalogQuerySession::from_entry(&archive, &entry, LANGUAGES, None)?;
    session.with_item_bounds(ALL, None, |snapshot| {
        let expected = catalog
            .markers
            .pointer(ITEM_BOUNDS)
            .ok_or("canonical item bounds")?;
        assert_eq!(
            &serde_json::json!({"availability": snapshot.availability(), "rows": snapshot.rows()}),
            expected,
            "complete item bounds including markers"
        );
        let first = snapshot
            .rows()
            .first()
            .ok_or("a physical bounds component")?;
        check_origin(
            &catalog,
            &format!("{ITEM_BOUNDS}/rows/0/componentOrdinal"),
            *first
                .owner_record_index()
                .value()
                .ok_or("physical owner index")?,
            first.component_ordinal().origin(),
            snapshot.source_inventory(),
        )?;
        Route::queried_rows(ITEM_BOUNDS, snapshot.rows(), None)
    })?
}

fn catalog(
    archive: &Archive,
    entry: &DataForgeEntry,
    publication_mode: CatalogPublicationMode,
) -> TestResult<FixtureCatalogs> {
    let mut options = CatalogOptions::new(UNIX_EPOCH);
    options.publication_mode = publication_mode;
    FixtureCatalogs::build(archive, entry, options)
}

fn encrypted_archive(database: &DataForgeBuilder) -> TestResult<(tempfile::TempDir, Archive)> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("equipment_configurations.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()).encrypted())
        .write_to(&path)?;
    Ok((
        directory,
        Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?,
    ))
}

fn check_origin(
    catalog: &FixtureCatalogs,
    field: &str,
    owner: u32,
    origin: &FieldOrigin,
    inventory: &SourceInventory,
) -> TestResult {
    assert_marker_inventory(inventory);
    assert_eq!(
        origin.contains_encrypted_source(),
        Some(true),
        "encrypted component field {field}"
    );
    assert!(
        origin.source_uses_refs().is_empty(),
        "marker-only component field {field}"
    );
    assert!(
        catalog.observed_uses(field, origin.source_set_complete())?.iter().any(|usage| {
            usage.scope() == InputScope::Payload
                && matches!(usage.location(),
                    SourceLocation::Subresource { namespace, indices, field }
                        if namespace == "dataforgeValue"
                            && matches!(indices.as_slice(), [record, _] if *record == u64::from(owner))
                            && field == "$value"
                )
        }),
        "the physical declared operand of {field} resolves in the Full producer"
    );
    Ok(())
}
