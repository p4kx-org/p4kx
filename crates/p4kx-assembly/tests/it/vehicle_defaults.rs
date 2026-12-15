// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_assembly::{
    ForgePalettes, PaletteFailure, PaletteProvider, PaletteRecordSelection, PaletteSelection,
};
use p4kx_dataforge::DataForge;
use p4kx_extraction::{Archive, DataForgeEntry, SourceLocation};
use p4kx_testkit::{
    DataForgeBuilder, TestEntity, TestEntry, TestModel, TestMtl, TestMtlMaterial, TestRecord,
};

use crate::assembly_support::{self, Fixture, TestResult};

const DECLARED: &str =
    r"Libs\Foundry/Records\TintPalettes/Vehicles/Manufacturer/Test/Shuttle/Factory.XML";
const BRAND: &str = "libs/foundry/records/tintpalettes/brand/test/shuttle/factory";

fn database(records: impl IntoIterator<Item = TestRecord>) -> Vec<u8> {
    records
        .into_iter()
        .fold(
            p4kx_testkit::entity_schema(DataForgeBuilder::new()),
            DataForgeBuilder::record,
        )
        .build()
}

fn shuttle() -> Result<Fixture, Box<dyn Error>> {
    let ship = TestEntity::new(1, "TEST_Shuttle", "entities/shuttle.xml")
        .geometry("Objects/Test/ship.cgf", Some("Objects/Test/hull"));
    let palette = p4kx_testkit::tint_palette_record(
        2,
        "shuttle/factory",
        [[255, 0, 0]; 3],
        [255; 3],
        [64; 3],
    );
    let database = database([ship.record(), palette]);
    let hull = TestMtlMaterial::new("Hull")
        .shader("HardSurface")
        .layer("Primary", "1");
    let library = TestMtl::single(&hull).with_default_palette(DECLARED);
    assembly_support::fixture(vec![
        TestEntry::stored(r"Data\Game2.dcb", database),
        TestEntry::stored(
            r"Data\Objects\Test\ship.cgf",
            TestModel::cube().single_file().cgf(),
        ),
        TestEntry::stored(r"Data\Objects\Test\hull.mtl", library.cryxml()),
    ])
}

#[test]
fn material_default_keeps_the_declaration_and_selects_the_brand_record() -> TestResult {
    let fixture = shuttle()?;
    let archive = Archive::open(&fixture.path)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    assert_eq!(
        ForgePalettes::new(&forge).guid_at(DECLARED),
        Err(PaletteFailure::Missing),
        "non-material lookups remain exact"
    );
    let record = forge.records_at_path(BRAND).next().ok_or("brand record")?;
    let expected = PaletteRecordSelection {
        index: record.index(),
        guid: record.guid(),
    };
    let assembly = super::assemble_ship(&archive, "TEST_Shuttle", true)?;
    let root = assembly.root().ok_or("shuttle hull")?;
    let material = root.materials().library().ok_or("hull material")?;
    assert_eq!(material.default_palette.as_deref(), Some(DECLARED));
    let source = root.palette_source().ok_or("resolved material default")?;
    assert!(
        matches!(
            source.selection(),
            PaletteSelection::MaterialDefault { library: Some(_) }
        ),
        "the authored MTL supplies the selector"
    );
    assert!(
        matches!(
            source.material_default_location(),
            Some(SourceLocation::Subresource { field, .. }) if field == "DefaultPalette"
        ),
        "the selector retains its original MTL field"
    );
    assert_eq!(source.records().selector, Some(expected));
    assert_eq!(source.records().palette, Some(expected));
    assert_eq!(
        root.palette().ok_or("hull palette")?.name,
        "shuttle/factory"
    );
    Ok(())
}

fn palette_record(guid: u128, path: &str) -> TestRecord {
    TestRecord::new(
        guid,
        "TintPaletteTree",
        format!("TintPaletteTree.Hull{guid}"),
        path,
    )
}

#[test]
fn the_declared_record_wins_over_the_brand_record() -> TestResult {
    let bytes = database([palette_record(1, BRAND), palette_record(2, DECLARED)]);
    let forge = DataForge::open(&bytes)?;
    let provider = ForgePalettes::new(&forge);
    let selected = provider.material_default_observed(DECLARED)?;
    assert_eq!(selected.value, provider.guid_at(DECLARED)?);
    assert_ne!(selected.value, provider.guid_at(BRAND)?);
    Ok(())
}

#[test]
fn a_conflicting_record_prevents_brand_selection() -> TestResult {
    let other = |path: &str| TestRecord::new(1, "GlobalResourceMaterial", "Other", path);
    let declared = palette_record(1, DECLARED);
    let brand = || palette_record(2, BRAND);
    for (case, records) in [
        ("other declared type", vec![other(DECLARED), brand()]),
        (
            "ambiguous declaration",
            vec![declared, palette_record(3, DECLARED), brand()],
        ),
        ("other brand type", vec![other(BRAND)]),
        ("ambiguous brand", vec![palette_record(1, BRAND), brand()]),
        (
            "shared GUID",
            vec![brand(), palette_record(2, "another/path")],
        ),
    ] {
        let bytes = database(records);
        let forge = DataForge::open(&bytes)?;
        let result = ForgePalettes::new(&forge).material_default_observed(DECLARED);
        assert!(
            matches!(result, Err(PaletteFailure::Unreadable { .. })),
            "{case}: {result:?}"
        );
    }
    Ok(())
}

#[test]
fn the_brand_path_requires_the_complete_vehicle_suffix() -> TestResult {
    const ROOT: &str = "libs/foundry/records/tintpalettes";
    for suffix in [
        "test/factory",
        "test/shuttle/extra/factory",
        "test//factory",
        "../shuttle/factory",
        "test/shuttle/.xml",
        "test/shuttle/factory.xml.xml",
    ] {
        let declared = format!("{ROOT}/vehicles/manufacturer/{suffix}");
        let bytes = database([palette_record(1, &format!("{ROOT}/brand/{suffix}"))]);
        let forge = DataForge::open(&bytes)?;
        let result = ForgePalettes::new(&forge).material_default_observed(&declared);
        assert!(
            matches!(result, Err(PaletteFailure::Missing)),
            "{suffix}: {result:?}"
        );
    }
    Ok(())
}
