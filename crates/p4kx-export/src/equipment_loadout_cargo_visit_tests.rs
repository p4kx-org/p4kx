// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, OpenOptions};
use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestLoadout};

use crate::CatalogError;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};

fn broken_loadouts(folder: &std::path::Path) -> Result<Archive, Box<dyn std::error::Error>> {
    let mut database = p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8));
    for (guid, name, path, broken) in [
        (3, "ACME_Healthy", "spaceships/healthy.xml", false),
        (2, "ACME_Part", "scitem/fixture/part.xml", true),
        (1, "ACME_Incomplete", "spaceships/incomplete.xml", true),
    ] {
        let mut entity =
            TestEntity::new(guid, name, format!("libs/foundry/records/entities/{path}"));
        if broken {
            entity = entity.loadout(TestLoadout::Xml("synthetic/broken.xml".to_owned()));
        }
        database = database.record(entity.record());
    }
    let path = folder.join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .entry(TestEntry::stored("Data/synthetic/broken.xml", "<broken>"))
        .write_to(&path)?;
    Ok(Archive::open(path)?)
}

#[test]
fn shared_failure_counts_rowless_owners() -> Result<(), Box<dyn std::error::Error>> {
    let folder = tempfile::tempdir()?;
    let archive = broken_loadouts(folder.path())?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let mut owners = Vec::new();
    let all =
        parsed.visit_loadouts::<CatalogError>(CatalogRecordSelection::All, None, |owner| {
            owners.push((
                owner.record_index,
                owner.row.is_some(),
                owner.dependencies.is_complete(),
            ));
            Ok(())
        })?;
    assert_eq!(
        owners,
        [(2, true, false), (1, false, false), (0, true, true)],
        "the same failed input affects owners with and without rows"
    );
    assert_eq!(all.owner_count, 3, "all physical owners");
    assert_eq!(all.row_count, 2, "only emitted rows");
    assert_eq!(
        all.owners_with_incomplete_dependencies, 2,
        "both affected owners"
    );
    assert!(
        !all.dependencies_complete,
        "the full scope includes failed reads"
    );

    let mut reduced_owners = Vec::new();
    let reduced = parsed.visit_reduced_loadouts::<CatalogError>(
        None,
        |_| Ok(Vec::new()),
        |owner| {
            reduced_owners.push((owner.root.record_index, owner.row.is_some()));
            Ok(())
        },
    )?;
    assert_eq!(
        reduced_owners,
        [(2, true), (1, true), (0, true)],
        "the reduced scope retains the portless Item diagnostic in canonical order"
    );
    assert_eq!(reduced.owner_count, all.owner_count);
    assert_eq!(reduced.row_count, reduced.owner_count);
    assert!(
        reduced.coverage.incomplete_fields.contains(&1),
        "the malformed Item XML must block publication"
    );
    assert_eq!(
        reduced.owners_with_incomplete_dependencies, all.owners_with_incomplete_dependencies,
        "both visitors retain the same failed dependency evidence"
    );
    assert!(
        !reduced.dependencies_complete,
        "the failed reads remain visible"
    );
    Ok(())
}

#[test]
fn recovered_directory_limits_empty_placement_coverage() -> Result<(), Box<dyn std::error::Error>> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    let database = p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .record(
            TestEntity::new(
                1,
                "ACME_Part",
                "libs/foundry/records/entities/scitem/fixture/part.xml",
            )
            .record(),
        )
        .build();
    let mut bytes = ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database))
        .entry(TestEntry::stored("Data/unrelated.xml", "<unused/>"))
        .build();
    for damaged in [false, true] {
        if damaged {
            crate::damaged_archive::remove_directory_record_and_end(&mut bytes)?;
        }
        std::fs::write(&path, &bytes)?;
        let archive = Archive::open_with(&path, OpenOptions::new().recover(true))?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let summary = session
            .parsed(None)?
            .visit_reduced_loadouts::<CatalogError>(None, |_| Ok(Vec::new()), |_| Ok(()))?;
        assert_eq!(
            summary.owner_count, 0,
            "the Item declares no ports or Loadout"
        );
        assert_eq!(
            summary.owners_with_incomplete_dependencies, 0,
            "no owner was visited"
        );
        assert_eq!(
            summary.dependencies_complete, !damaged,
            "directory coverage is independent of the owner count"
        );
    }
    Ok(())
}
