// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_extraction::Archive;
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestRecord, TestStruct, test_key,
    write_build_manifest,
};

use super::{
    Family, MissionDisposition, MissionOwnerDefinitionRow, TestResult, visit_expected_definitions,
};

#[test]
fn mission_owner_marker_visitor_matches_the_original_archive_input() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive_path = folder.path().join("Data.p4k");
    let database = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("ContractTemplate"))
        .structure(TestStruct::new("MissionBrokerEntry"))
        .record(TestRecord::new(
            1,
            "ContractTemplate",
            "ContractTemplate.Container",
            "libs/foundry/records/contracts/contracttemplates/container.xml",
        ))
        .record(TestRecord::new(
            2,
            "MissionBrokerEntry",
            "MissionBrokerEntry.Cargo",
            "libs/foundry/records/missionbroker/cargo.xml",
        ))
        .build();
    write_build_manifest(folder.path(), "fixture", "5.0.0", "1", "fixture-1")?;
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database).encrypted())
        .write_to(&archive_path)?;
    let archive = Archive::open_with_key(archive_path, Some(test_key()))?;
    let census = MissionDisposition {
        owners: 1,
        skipped: 0,
    };
    for (family, occurrence) in [(Family::Templates, 0), (Family::Brokers, 1)] {
        let availability = visit_expected_definitions(&archive, family, census, |snapshot| {
            let header = match &snapshot.row {
                MissionOwnerDefinitionRow::ContractTemplate(row) => row.header(),
                MissionOwnerDefinitionRow::MissionBrokerEntry(row) => row.header(),
                _ => return Err("a foreign definition family was visited".into()),
            };
            assert_eq!(
                header.record_index().value(),
                Some(&occurrence),
                "the original owner slot survives"
            );
            assert_eq!(
                header.guid().origin().contains_encrypted_source(),
                Some(true),
                "the original DCB input is encrypted"
            );
            Ok(())
        })?;
        assert!(
            matches!(availability, DatasetAvailability::Available),
            "the admitted family has exactly one observed owner"
        );
    }
    Ok(())
}
