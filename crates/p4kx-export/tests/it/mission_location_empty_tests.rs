// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::path::Path;

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::{
    self, CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
    DatasetAvailability, MissionLocationTemplateSnapshot,
};
use p4kx_extraction::{Archive, CancelToken, Language};
use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntry, TestRecord, TestStruct};

use super::TestResult;
use crate::spawns_fixture::{LOCATION_A, LOCATION_DEV};

#[test]
fn empty_mission_location_template_queries_skip_tags_and_locked_locales() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = locked_locale_archive(folder.path())?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    for (selection, skipped) in [
        (CatalogRecordSelection::All, 1),
        (CatalogRecordSelection::RecordIndex(0), 0),
        (CatalogRecordSelection::RecordIndex(1), 1),
        (CatalogRecordSelection::RecordIndex(u32::MAX), 0),
    ] {
        catalog_queries::with_mission_location_templates(
            &archive,
            selection,
            CatalogLanguageSelection::Selected(&[Language::English]),
            None,
            |snapshot| {
                check_empty_template(&snapshot, skipped);
                crate::mission_location_values::check(&parsed, selection, &snapshot)
            },
        )??;
    }
    assert_eq!(
        archive.key_demand().snapshot().unread(),
        0,
        "the locked locale remains unread"
    );
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(
        matches!(
            parsed.values_only().with_mission_location_templates(
                CatalogRecordSelection::All,
                Some(&cancel),
                |_| panic!("cancelled values query must not call the reader"),
            ),
            Err(CatalogError::Cancelled)
        ),
        "a cancelled values query yields no templates"
    );
    assert!(
        matches!(
            catalog_queries::with_mission_location_templates(
                &archive,
                CatalogRecordSelection::All,
                CatalogLanguageSelection::Selected(&[]),
                Some(&cancel),
                |_| panic!("cancelled query must not call the reader"),
            ),
            Err(CatalogError::Cancelled)
        ),
        "a cancelled query yields no snapshot"
    );
    Ok(())
}

fn check_empty_template(snapshot: &MissionLocationTemplateSnapshot<'_>, skipped: usize) {
    assert!(
        matches!(snapshot.availability, DatasetAvailability::Available),
        "the source declares the type"
    );
    assert_eq!(
        snapshot.coverage.skipped_leftovers, skipped,
        "only in-scope leftovers"
    );
    assert_eq!(
        snapshot.requested_languages,
        [Language::English],
        "caller language policy preserved"
    );
    assert!(
        snapshot.available_languages.is_empty(),
        "nothing needs opened locale data"
    );
    assert!(snapshot.rows.is_empty(), "nothing is admitted");
    assert!(snapshot.game_texts.is_empty(), "no selected text");
    assert!(snapshot.tag_issues.is_none(), "no Tag graph built");
}

fn locked_locale_archive(folder: &Path) -> Result<Archive, Box<dyn Error>> {
    let path = folder.join("fixture.p4k");
    let owner = "MissionLocationTemplate";
    let unrelated = "Unrelated";
    let path_prefix = "libs/foundry/records/missiondata/pu_locations/";
    let source = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new(owner))
        .structure(TestStruct::new(unrelated))
        .record(TestRecord::new(
            LOCATION_A,
            unrelated,
            "Unrelated.Other",
            format!("{path_prefix}other.xml"),
        ))
        .record(TestRecord::new(
            LOCATION_DEV,
            owner,
            "MissionLocationTemplate.dev_temp",
            format!("{path_prefix}dev_temp.xml"),
        ))
        .build();
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", source))
        .entry(
            TestEntry::stored(Language::English.global_ini_path(), b"locked=fixture\n").encrypted(),
        )
        .write_to(&path)?;
    Ok(Archive::open(path)?)
}
