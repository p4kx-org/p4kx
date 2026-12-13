// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{Archive, DataForgeEntry};
use serde_json::Value;

use super::{ROWS, TestResult};
use crate::component_sdk_parity::ComponentSdkParity;

const EXPLOSIVES: &str = "/configurations/explosives/rows";

#[cfg(test)]
#[expect(
    dead_code,
    reason = "The marker parity witness uses the readable ordnance fixture."
)]
#[path = "../it/catalog_missile_configuration_fixture.rs"]
mod fixture;

#[test]
fn missile_markers_match_full_physical_slots_and_reject_changed_encryption() -> TestResult {
    use p4kx_export::{CatalogOptions, CatalogPublicationMode, build_catalog_from};
    use p4kx_testkit::{ArchiveBuilder, TestEntry, test_key, write_build_manifest};
    use std::time::UNIX_EPOCH;

    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    write_build_manifest(
        directory.path(),
        "fixture",
        "1.2.3",
        "456",
        "ordnance-witness",
    )?;
    let bytes = fixture::database(fixture::Layout::Exact).build();
    ArchiveBuilder::new()
        .entry(TestEntry::stored(r"Data\Game2.dcb", bytes).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(test_key()))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let owner = forge
        .records()
        .find(|row| {
            row.name()
                .is_ok_and(|name| name == "EntityClassDefinition.FixtureMissile")
        })
        .ok_or("physical missile Record")?
        .index();
    let options = CatalogOptions {
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..CatalogOptions::new(UNIX_EPOCH)
    };
    let produced = build_catalog_from(&archive, &entry, options.with_full_provenance())?;
    let mut catalog: Value = serde_json::from_slice(produced.json())?;
    compare(&archive, &entry, &catalog, owner)?;
    let marker = catalog
        .pointer_mut(&format!(
            "{ROWS}/0/componentOrdinal/containsEncryptedSource"
        ))
        .ok_or("original missile component marker")?;
    *marker = Value::Bool(false);
    assert!(
        compare(&archive, &entry, &catalog, owner).is_err(),
        "a changed physical slot marker must fail the independent Catalog comparison"
    );
    Ok(())
}

pub(super) fn compare(
    archive: &Archive,
    entry: &DataForgeEntry,
    catalog: &Value,
    owner: u32,
) -> TestResult {
    let comparison = ComponentSdkParity::new(archive, entry, catalog)?;
    let session = CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let parsed = session
        .parsed(None)
        .map_err(|_| "parse the same DataForge for the ordnance SDK")?;
    let selection = CatalogRecordSelection::RecordIndex(owner);
    parsed
        .with_missile_configurations(selection, None, |snapshot| {
            comparison.compare_markers(ROWS, owner, &snapshot)
        })
        .map_err(|_| "query missile configuration for the installed owner")??;
    parsed
        .with_explosives(selection, None, |snapshot| {
            comparison.compare_markers(EXPLOSIVES, owner, &snapshot)
        })
        .map_err(|_| "query explosive configuration for the installed owner")??;
    Ok(())
}
