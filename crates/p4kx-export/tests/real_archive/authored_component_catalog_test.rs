// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::fuel::FuelTank;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{Archive, DataForgeEntry, Value as Original};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestInstance, TestStruct, TestType,
    TestValue, entity_schema, write_build_manifest,
};

use super::{CatalogComponentEvidence, TestResult};
use crate::real_archive_item_components::{cell, single};

const TANK: &str = "SCItemFuelTankParams";
const FIELD: &str = "hydrogenMaxFlowMultiplier";
const OWNER: &str = "libs/foundry/records/entities/scitem/ships/fuel/fixture.xml";

#[test]
fn scoped_component_witness_joins_original_full_and_sdk_marker() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    write_build_manifest(directory.path(), "fixture", "1.2.3", "456", "fuel-witness")?;
    ArchiveBuilder::new()
        .entry(TestEntry::stored(r"Data\Game2.dcb", database()))
        .write_to(&path)?;
    let archive = Archive::open(&path)?;
    let build = archive.build().ok_or("the fixture Build manifest")?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let owner = forge
        .records_at_path(OWNER)
        .next()
        .ok_or("the fixture's selected physical owner")?;
    let evidence = CatalogComponentEvidence::new(&archive, &entry, &forge, build)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    session.parsed(None)?.with_fuel_tanks(
        CatalogRecordSelection::RecordIndex(owner.index()),
        None,
        |snapshot| {
            evidence.verify(
                &snapshot,
                owner.index(),
                &[TANK],
                "/configurations/fuelTanks/rows",
                FuelTank::owner,
                |_, output, original, trace| {
                    let Some(raw @ Original::Single(_)) = original.field(FIELD) else {
                        return Err("the selected original fuel multiplier is a Single".into());
                    };
                    let multiplier = cell(output, FIELD)?;
                    single(original, FIELD, multiplier)?;
                    trace.check(multiplier, raw, "payload")
                },
            )
        },
    )?
}

fn database() -> Vec<u8> {
    let other = "libs/foundry/records/entities/scitem/ships/fuel/fixture-other.xml";
    [
        ("FixtureTank", OWNER, 1, -0.0),
        ("OtherTank", other, 2, 1.0),
    ]
    .into_iter()
    .fold(
        entity_schema(DataForgeBuilder::new().version(8)).structure(
            TestStruct::new(TANK)
                .parent("DataForgeComponentParams")
                .field(FIELD, TestType::Single),
        ),
        |builder, (name, path, guid, multiplier)| {
            let fuel = TestInstance::new(TANK).value(FIELD, TestValue::Single(multiplier));
            builder.record(
                TestEntity::new(guid, name, path)
                    .attach_type("Misc")
                    .component(TestValue::Struct(fuel))
                    .record(),
            )
        },
    )
    .build()
}
