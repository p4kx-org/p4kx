// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::CatalogOptions;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestInstance, TestStruct, TestType,
    TestValue, entity_schema,
};

use super::super::LOOT_GENERATION;
use super::component_parity::marker_parity;
use super::{Route, TestResult};
use crate::sdk_fixture_catalogs::FixtureCatalogs;

const COMPONENT: &str = "LootGenerationComponentParams";

pub(super) fn read() -> TestResult<Route> {
    let (_directory, archive) = fixture()?;
    let entry = DataForgeEntry::read(&archive)?;
    let options = CatalogOptions::new(UNIX_EPOCH);
    let catalog = FixtureCatalogs::build(&archive, &entry, options)?;
    CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?
    .with_loot_generation_components(CatalogRecordSelection::All, None, |snapshot| {
        marker_parity(LOOT_GENERATION, &snapshot, &catalog)?;
        Route::queried_rows(LOOT_GENERATION, snapshot.rows(), None)
    })?
}

fn fixture() -> TestResult<(tempfile::TempDir, Archive)> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("loot_generation.p4k");
    let database = entity_schema(DataForgeBuilder::new().version(8))
        .structure(
            TestStruct::new(COMPONENT)
                .parent("DataForgeComponentParams")
                .field("fixtureWeight", TestType::UInt32),
        )
        .record(
            TestEntity::new(1, "FixtureLoot", "synthetic-outside-catalog/fixture.xml")
                .attach_type("Misc")
                .component(TestValue::Struct(
                    TestInstance::new(COMPONENT).value("fixtureWeight", TestValue::UInt32(3)),
                ))
                .record(),
        )
        .build();
    ArchiveBuilder::new()
        .entry(TestEntry::stored(r"Data\Game2.dcb", database))
        .write_to(&path)?;
    Ok((directory, Archive::open(path)?))
}
