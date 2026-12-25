// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_testkit::{ArchiveBuilder, TestEntry, TestRecord, cargo_grid_facility_database};

use super::super::owner_groups::OWNER_GROUP_SIZE;
use super::{Family, Query};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, equipment,
};
use crate::catalog_query_session::CatalogQuerySource;
use crate::catalog_read::original::OriginalValueFact;

type TestResult = Result<(), Box<dyn std::error::Error>>;

const FIRST_COPY: u32 = 4;
const GRID_INSTANCE: u16 = 1;

fn archive(directory: &std::path::Path) -> Result<Archive, Box<dyn std::error::Error>> {
    let mut database = cargo_grid_facility_database();
    for instance in [u16::MAX, GRID_INSTANCE] {
        for index in 0..OWNER_GROUP_SIZE {
            database = database.record(
                TestRecord::new(
                    0xf1167,
                    p4kx_assembly::ENTITY_TYPE,
                    format!("EntityClassDefinition.Grid{instance}_{index}"),
                    format!(
                        "libs/foundry/records/entities/scitem/fixture/grid{instance}_{index}.xml"
                    ),
                )
                .with_instance_index(instance),
            );
        }
    }
    let path = directory.join("facilities.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .write_to(&path)?;
    Ok(Archive::open(path)?)
}

#[test]
fn values_only_skips_optional_observations_on_a_readable_grid() -> TestResult {
    const GRID: u32 = 1;
    let directory = tempfile::tempdir()?;
    let archive = archive(directory.path())?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let before = OriginalValueFact::observation_count();
    parsed
        .values_only()
        .with_cargo_grids(GRID, None, |values| {
            assert_eq!(values.rows.len(), 1, "selected physical grid");
            assert!(
                values.rows[0].inventory_container.is_some(),
                "resolved capacity input"
            );
        })?;
    let after = OriginalValueFact::observation_count();
    assert_eq!(after, before, "no optional field observations");
    parsed.with_cargo_grids(GRID, None, |snapshot| {
        assert_eq!(snapshot.rows().len(), 1, "checked grid");
    })?;
    assert!(
        OriginalValueFact::observation_count() > after,
        "checked observations"
    );
    Ok(())
}

#[test]
fn facility_and_item_source_plans_bound_trees_and_preserve_aliases() -> TestResult {
    let directory = tempfile::tempdir()?;
    let archive = archive(directory.path())?;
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
    for family in [Family::Facilities, Family::ItemSources] {
        verify_bounded_plan(&query, family)?;
    }
    let alias = forge.record(FIRST_COPY).ok_or("physical alias")?.guid();
    let aliases = Query {
        selection: CatalogRecordSelection::Guid(alias),
        ..query
    };
    verify_bounded_plan(&aliases, Family::ItemSources)
}

fn verify_bounded_plan(query: &Query<'_>, family: Family) -> TestResult {
    let mut plan = query.owner_groups(family, None, None)?;
    assert!(plan.is_batched(), "only a bounded set of trees is decoded");
    let mut owners = Vec::new();
    let mut indices = Vec::new();
    loop {
        plan.fill(&mut owners, None)?;
        if owners.is_empty() {
            break;
        }
        assert!(owners.len() <= OWNER_GROUP_SIZE, "bounded tree group");
        indices.extend(owners.iter().map(|owner| owner.record.index()));
        owners.clear();
    }
    let size = u32::try_from(OWNER_GROUP_SIZE)?;
    let valid = FIRST_COPY + size;
    let mut expected = (valid..valid + size).collect::<Vec<_>>();
    match (family, query.selection) {
        (Family::Facilities, _) => expected.insert(0, 1),
        (Family::ItemSources, CatalogRecordSelection::All) => expected.push(1),
        (Family::ItemSources, CatalogRecordSelection::Guid(_)) => {}
        _ => return Err("unsupported fixture family".into()),
    }
    assert_eq!(
        indices, expected,
        "physical facility order and stable Item GUID order"
    );
    assert_eq!(
        plan.finish().unreadable_bodies,
        (FIRST_COPY..valid).collect::<Vec<_>>(),
        "unreadable group remains visible"
    );
    Ok(())
}

#[test]
fn facility_snapshot_keeps_duplicate_guid_owners_after_an_unreadable_group() -> TestResult {
    let directory = tempfile::tempdir()?;
    let archive = archive(directory.path())?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let guid = forge
        .record(FIRST_COPY)
        .ok_or("missing duplicate owner")?
        .guid();
    let size = u32::try_from(OWNER_GROUP_SIZE)?;
    let valid = FIRST_COPY + size;
    equipment::with_facilities(
        &archive,
        CatalogRecordSelection::Guid(guid),
        None,
        |snapshot| {
            assert_eq!(snapshot.rows().len(), OWNER_GROUP_SIZE);
            for (owner, index) in snapshot.rows().iter().zip(valid..valid + size) {
                assert_eq!(owner.facilities.len(), 1);
                assert_eq!(
                    owner.facilities[0].owner().record_index().value(),
                    Some(&index)
                );
            }
            assert_eq!(
                snapshot.coverage().unreadable_bodies,
                (FIRST_COPY..valid).collect::<Vec<_>>()
            );
        },
    )?;
    Ok(())
}
