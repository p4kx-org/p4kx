// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{Archive, ArchiveWatch, DataForgeEntry};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestRecord, TestStruct, TestType, TestValue,
    test_key,
};

use super::super::{FAMILY, verify_original};
use super::{Rewards, TestResult};
use crate::real_archive_catalog_table_parity::require_marker_inventory;

#[test]
fn reputation_reward_markers_match_original_signed_payloads() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database()).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(test_key()))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let original = Rewards::read(&archive, &entry)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    session.with_reputation_reward_amounts(CatalogRecordSelection::All, None, |sdk| {
        require_marker_inventory(&sdk.source_inventory)?;
        let observed = verify_original(&forge, &original, &sdk, &ArchiveWatch::new(&archive))?;
        assert_eq!(
            [observed.negative, observed.zero, observed.positive],
            [1, 1, 1],
            "all Int32 signs exercise the installed reward proof"
        );
        Ok(())
    })?
}

fn database() -> Vec<u8> {
    let mut database = DataForgeBuilder::new().version(8).structure(
        TestStruct::new(FAMILY)
            .field("reputationAmount", TestType::Int32)
            .field("editorName", TestType::String),
    );
    for (id, name, amount) in [(1, "Negative", -400), (2, "Zero", 0), (3, "Positive", 500)] {
        database = database.record(
            TestRecord::new(
                id,
                FAMILY,
                name,
                format!(
                    "libs/foundry/records/reputation/rewards/missionrewards_reputation/{name}.xml"
                ),
            )
            .value("reputationAmount", TestValue::Int32(amount))
            .value("editorName", TestValue::text(name)),
        );
    }
    database.build()
}
