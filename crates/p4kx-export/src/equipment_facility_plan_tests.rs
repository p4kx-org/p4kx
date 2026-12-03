// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_testkit::{ArchiveBuilder, TestEntry, TestRecord, cargo_grid_facility_database};

use super::{Family, Query};
use crate::catalog_queries::CatalogRecordSelection;
use crate::catalog_query_session::CatalogQuerySource;

#[test]
fn facility_plan_skips_unrelated_bodies_and_keeps_uncertain_owners()
-> Result<(), Box<dyn std::error::Error>> {
    let database = cargo_grid_facility_database().record(
        TestRecord::new(
            0xf1166,
            p4kx_assembly::ENTITY_TYPE,
            "EntityClassDefinition.Unreadable",
            "libs/foundry/records/entities/scitem/fixture/unreadable.xml",
        )
        .with_instance_index(u16::MAX),
    );
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("facilities.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let query = Query {
        archive: &archive,
        entry: CatalogQuerySource::markers(&entry),
        forge: &forge,
        selection: CatalogRecordSelection::All,
        languages: &[],
        cancel: None,
    };
    let plan = query.plan(Family::Facilities, None, None)?;
    let [grid] = plan.owners.as_slice() else {
        return Err("only the physical grid owner needs a decoded tree".into());
    };
    assert_eq!(
        grid.record.index(),
        1,
        "the ship references the separate grid owner"
    );
    assert_eq!(
        plan.coverage.unreadable_bodies,
        [4],
        "uncertain owners retain coverage"
    );
    Ok(())
}
