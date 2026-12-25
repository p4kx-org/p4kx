// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::equipment::paints::{
    self, PaintCompatibilityStatus, PaintLinkSelection, PaintSelection,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
};
use p4kx_export::{CatalogOptions, CatalogPublicationMode};
use p4kx_extraction::{Archive, Guid, SourcedValue};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue,
};
use serde_json::{Value, json};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const PAINT: u128 = 0xc1;
const LOGO: u128 = 0xc2;
const PALETTE: u128 = 0xc3;
const SHIP: u128 = 0xc4;
const TEMPLATE: u128 = 0xc5;
const MISSING: u128 = 0xc6;

fn schema() -> DataForgeBuilder {
    let definition = super::item_definition().field(
        "Manufacturer",
        TestType::ReferenceTo("SCItemManufacturer".to_owned()),
    );
    super::with_definition(definition)
        .structure(TestStruct::new("SCItemManufacturer").field("Code", TestType::String))
        .structure(TestStruct::new("TintPaletteTree").field("name", TestType::String))
        .structure(
            super::component("SGeometryResourceParams").field("Geometry", super::class("Node")),
        )
        .structure(
            TestStruct::new("Node")
                .field("Tags", TestType::String)
                .field("Geometry", super::class("GeometryData"))
                .array("SubGeometry", super::class("Node")),
        )
        .structure(
            TestStruct::new("GeometryData")
                .field("Slot", TestType::String)
                .field("Palette", super::class("TintPaletteRef")),
        )
        .structure(TestStruct::new("TintPaletteRef").field(
            "RootRecord",
            TestType::ReferenceTo("TintPaletteTree".to_owned()),
        ))
}

fn node(tag: &str, palette: TestValue, children: Vec<TestValue>) -> TestValue {
    let palette = TestInstance::new("TintPaletteRef").value("RootRecord", palette);
    let data = TestInstance::new("GeometryData")
        .value("Slot", TestValue::text("Main"))
        .value("Palette", TestValue::Struct(palette));
    TestValue::Struct(
        TestInstance::new("Node")
            .value("Tags", TestValue::text(tag))
            .value("Geometry", TestValue::Struct(data))
            .value("SubGeometry", TestValue::Array(children)),
    )
}

fn paint(id: u128, name: &str, second: u128) -> TestRecord {
    let definition = TestInstance::new("SItemDefinition")
        .value("Type", TestValue::text("Paints"))
        .value("Tags", TestValue::text("Paint_Blue"))
        .value("RequiredTags", TestValue::text(""))
        .value("Manufacturer", TestValue::Reference(LOGO));
    let attachment = TestInstance::new("SAttachableComponentParams")
        .value("AttachDef", TestValue::Struct(definition));
    let preview = node("ui_preview", TestValue::Reference(PALETTE), Vec::new());
    let stored = node(
        "inventoryStoredEntity",
        TestValue::Reference(second),
        Vec::new(),
    );
    let root = node("", TestValue::Null, vec![preview, stored]);
    let component = TestInstance::new("SGeometryResourceParams").value("Geometry", root);
    super::entity(
        id,
        name,
        &format!("scitem/ships/paints/{name}"),
        vec![TestValue::Struct(attachment), TestValue::Struct(component)],
    )
}

fn fixture(second: u128) -> TestResult<(tempfile::TempDir, Archive)> {
    let database = schema()
        .record(paint(PAINT, "FixtureBlue", second))
        .record(paint(TEMPLATE, "FixtureBlue_Template", second))
        .record(
            TestRecord::new(LOGO, "SCItemManufacturer", "Brand", "fixtures/logo.xml")
                .value("Code", TestValue::text("")),
        )
        .record(TestRecord::new(
            PALETTE,
            "TintPaletteTree",
            "UnrelatedName",
            "fixtures/other.xml",
        ))
        .record(super::ship(
            SHIP,
            "ACAS_Blue",
            "",
            "",
            vec![super::port("Paint_Blue", "Paint_Blue", "Paints")],
        ));
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .write_to(&path)?;
    Ok((dir, Archive::open(path)?))
}

fn guid(id: u128) -> TestResult<Guid> {
    Ok(format!("00000000-0000-0000-0000-{id:012x}").parse()?)
}

const fn options() -> CatalogOptions<'static> {
    let mut options = CatalogOptions::new(UNIX_EPOCH);
    options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    options
}

#[test]
fn repeated_palette_uses_keep_distinct_source_coordinates() -> TestResult {
    let (_dir, archive) = fixture(PALETTE)?;
    let built = p4kx_export::build_catalog(&archive, options().with_full_provenance())?;
    let catalog: Value = serde_json::from_slice(built.json())?;
    let appearance = &catalog["paints"][0]["appearance"];
    let slots = &appearance["paletteSlots"];
    let preview = &slots[0]["paletteGuid"]["sourceUsesRefs"];
    let inventory = &slots[1]["paletteGuid"]["sourceUsesRefs"];
    for evidence in [
        preview,
        inventory,
        &appearance["logoGuid"]["sourceUsesRefs"],
    ] {
        assert!(
            evidence.as_array().is_some_and(|uses| !uses.is_empty()),
            "each authored reference carries evidence"
        );
    }
    assert_ne!(
        preview, inventory,
        "each occurrence has its own source field"
    );
    Ok(())
}

#[test]
fn values_keep_logo_and_repeated_or_dangling_palette_links() -> TestResult {
    for second in [PALETTE, MISSING] {
        let (_dir, archive) = fixture(second)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let values = parsed.values_only();
        let selection = PaintSelection::Guid(guid(PAINT)?);
        let checked = parsed.read_paint_compatibility(selection, None)?;
        let read = values.read_paint_compatibility(selection, None)?;
        let original = checked.row.ok_or("concrete Paint")?;
        assert_eq!(read.paint_record_indices, [0], "template excluded");
        crate::sdk_marker_values::check(std::slice::from_ref(&original), read.row.as_slice())?;
        for link in [
            PaintLinkSelection::Paints(CatalogRecordSelection::RecordIndex(0)),
            PaintLinkSelection::Vehicle(guid(SHIP)?),
            PaintLinkSelection::Logo(guid(LOGO)?),
            PaintLinkSelection::Palette(guid(second)?),
        ] {
            let summary = values.visit_paint_links(link, None, |owner| {
                assert!(
                    link.matches(&owner),
                    "the projected row keeps the selection"
                );
                crate::sdk_marker_values::check(
                    std::slice::from_ref(&original),
                    std::slice::from_ref(owner.paint()),
                )
            })?;
            assert_eq!(summary.row_count, 1, "one Paint per match for {link:?}");
        }
        let empty = values.visit_paint_links(
            PaintLinkSelection::Logo(guid(PALETTE)?),
            None,
            |_| -> TestResult { Err("a palette is not the selected logo".into()) },
        )?;
        assert_eq!(empty.row_count, 0, "no matching logo");
        assert!(
            empty.fleet.is_none(),
            "appearance filtering precedes fleet reads"
        );
        let template =
            values.read_paint_compatibility(PaintSelection::Guid(guid(TEMPLATE)?), None)?;
        assert!(
            template.row.is_none() && template.fleet.is_none(),
            "development leftover"
        );
        assert_eq!(
            template.paint_records.skipped_leftovers, 1,
            "one excluded physical owner"
        );
    }
    Ok(())
}

fn verify_appearance(appearance: &paints::PaintAppearance) -> TestResult {
    let logo = appearance
        .logo_guid
        .as_ref()
        .and_then(SourcedValue::value)
        .ok_or("logo")?;
    assert_eq!(logo.get(), guid(LOGO)?, "a logo needs no manufacturer code");
    assert_eq!(appearance.palette_slots.len(), 2, "one slot per occurrence");
    for (index, tag) in ["ui_preview", "inventoryStoredEntity"].iter().enumerate() {
        let slot = appearance.palette_slots.get(index).ok_or("palette slot")?;
        assert_eq!(slot.component_index, 1, "original geometry component");
        assert_eq!(slot.sub_geometry_indices, [index], "original child ordinal");
        assert_eq!(
            slot.tags
                .as_ref()
                .and_then(SourcedValue::value)
                .map(String::as_str),
            Some(*tag),
            "node tag identifies this use"
        );
        assert_eq!(
            slot.slot
                .as_ref()
                .and_then(SourcedValue::value)
                .map(String::as_str),
            Some("Main"),
            "geometry slot label"
        );
        assert_eq!(
            slot.palette_guid.value().ok_or("palette")?.get(),
            guid(PALETTE)?,
            "authored palette GUID"
        );
    }
    Ok(())
}

#[test]
fn paint_links_retain_both_slots_across_query_and_catalog() -> TestResult {
    let (_dir, archive) = fixture(PALETTE)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let queries = session.parsed(None)?;
    let row = queries
        .read_paint_compatibility(PaintSelection::Guid(guid(PAINT)?), None)?
        .row
        .ok_or("concrete paint")?;
    assert!(row.ship_guids().eq([guid(SHIP)?]), "fitting vehicle");
    let appearance = row.appearance().ok_or("paint appearance")?;
    verify_appearance(appearance)?;
    let marker = serde_json::to_value(row)?;
    let catalog: Value =
        serde_json::from_slice(p4kx_export::build_catalog(&archive, &options())?.json())?;
    assert_eq!(
        catalog["catalog"]["paints"],
        json!([marker]),
        "SDK and standard rows agree"
    );
    for selection in [
        PaintLinkSelection::Paints(CatalogRecordSelection::Guid(guid(PAINT)?)),
        PaintLinkSelection::Vehicle(guid(SHIP)?),
        PaintLinkSelection::Logo(guid(LOGO)?),
        PaintLinkSelection::Palette(guid(PALETTE)?),
    ] {
        let summary = queries.visit_paint_links(selection, None, |owner| {
            assert_eq!(
                serde_json::to_value(owner.paint())?,
                marker,
                "same complete row"
            );
            Ok::<_, Box<dyn Error>>(())
        })?;
        assert_eq!(summary.row_count, 1, "one row, even for two matching slots");
        assert!(summary.is_complete(), "complete fixture");
    }
    let template = session.read_paint_compatibility(PaintSelection::Guid(guid(TEMPLATE)?), None)?;
    assert_eq!(
        template.status,
        PaintCompatibilityStatus::NotFound,
        "excluded template"
    );
    Ok(())
}

#[test]
fn one_visit_can_test_several_selectors_against_each_physical_owner() -> TestResult {
    let (_dir, archive) = fixture(PALETTE)?;
    let all = PaintLinkSelection::Paints(CatalogRecordSelection::All);
    let matches = [
        all,
        PaintLinkSelection::Paints(CatalogRecordSelection::Guid(guid(PAINT)?)),
        PaintLinkSelection::Paints(CatalogRecordSelection::RecordIndex(0)),
        PaintLinkSelection::Vehicle(guid(SHIP)?),
        PaintLinkSelection::Logo(guid(LOGO)?),
        PaintLinkSelection::Palette(guid(PALETTE)?),
    ];
    let misses = [
        PaintLinkSelection::Paints(CatalogRecordSelection::Guid(guid(TEMPLATE)?)),
        PaintLinkSelection::Paints(CatalogRecordSelection::RecordIndex(1)),
        PaintLinkSelection::Vehicle(guid(PAINT)?),
        PaintLinkSelection::Logo(guid(PALETTE)?),
        PaintLinkSelection::Palette(guid(LOGO)?),
        PaintLinkSelection::Logo(guid(MISSING)?),
        PaintLinkSelection::Palette(guid(MISSING)?),
    ];
    let summary = paints::visit_paint_links(&archive, all, None, |row| {
        for selection in matches {
            assert!(
                selection.matches(&row),
                "expected a match for {selection:?}"
            );
        }
        for selection in misses {
            assert!(
                !selection.matches(&row),
                "unexpected match for {selection:?}"
            );
        }
        Ok::<_, Box<dyn Error>>(())
    })?;
    assert_eq!(summary.row_count, 1, "one visit per concrete Paint");
    assert!(summary.is_complete(), "complete fixture");
    Ok(())
}

#[test]
fn paint_links_keep_dangling_guids_and_exclude_missing_owners() -> TestResult {
    let (_dir, archive) = fixture(MISSING)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let selected =
        session.visit_paint_links(PaintLinkSelection::Palette(guid(MISSING)?), None, |row| {
            let slots = &row.paint().appearance().ok_or("appearance")?.palette_slots;
            let slot = slots.get(1).ok_or("inventory slot")?;
            assert_eq!(
                slot.palette_guid.value().ok_or("dangling GUID")?.get(),
                guid(MISSING)?,
                "missing palette retains its original target GUID"
            );
            Ok::<_, Box<dyn Error>>(())
        })?;
    assert_eq!(selected.row_count, 1, "retained the authored link");
    let empty = paints::visit_paint_links(
        &archive,
        PaintLinkSelection::Logo(guid(PALETTE)?),
        None,
        |_| Err::<(), Box<dyn Error>>("palette cannot match the logo selector".into()),
    )?;
    assert!(
        matches!(empty.availability, DatasetAvailability::Absent),
        "no matching logo"
    );
    assert!(
        empty.ship_records.is_none(),
        "no fleet read without candidates"
    );
    Ok(())
}
