// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_export::{CatalogOptions, Filter};
use p4kx_extraction::{Archive, DataForgeEntry, SourceUseRole};
use serde_json::Value;

use super::super::fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};
use super::super::reputation_fixture as fixture;
use super::{Route, TestResult};

pub(super) const DATASET: &str = "/contractScenarios";

pub(super) fn read() -> TestResult<Route> {
    let folder = tempfile::tempdir()?;
    let archive = Archive::open_with_key(
        fixture::write_archive(folder.path())?,
        Some(p4kx_testkit::test_key()),
    )?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let mut records = forge.records().filter(|record| {
        record
            .type_name()
            .is_ok_and(|name| name == "ScenarioProgress")
    });
    let record = records.next().ok_or("physical scenario fixture")?;
    assert!(
        records.next().is_none(),
        "one physical scenario in the fixture"
    );
    let filter = Filter::new("contractscenarios");
    let options = CatalogOptions {
        filter: Some(&filter),
        ..CatalogOptions::new(UNIX_EPOCH)
    };
    let catalogs = FixtureCatalogs::build(&archive, &entry, options)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    session.with_contract_scenarios(
        CatalogRecordSelection::RecordIndex(record.index()),
        None,
        |snapshot| -> TestResult<Route> {
            let rows = serde_json::to_value(&snapshot.rows)?;
            assert_eq!(
                catalogs.markers.pointer(DATASET),
                Some(&rows),
                "every field and marker of the selected scenario"
            );
            assert!(
                snapshot.coverage.unreadable_headers.is_empty()
                    && snapshot.coverage.unreadable_bodies.is_empty()
                    && snapshot.coverage.incomplete_fields.is_empty(),
                "selected original properties are readable"
            );
            assert_marker_inventory(&snapshot.source_inventory);
            verify_reward(&rows, &catalogs)?;
            Route::queried_rows(DATASET, &snapshot.rows, None)
        },
    )?
}

fn verify_reward(rows: &Value, catalogs: &FixtureCatalogs) -> TestResult {
    let field = "/0/factionRewardTiers/value/0/value/factionReputation/value/guid";
    let sources = catalogs.contributors(&format!("{DATASET}{field}"))?;
    assert!(
        sources
            .iter()
            .any(|source| source.role() == SourceUseRole::Payload),
        "the Full producer resolves an actual contributor on this reputation GUID"
    );
    assert_eq!(
        rows.pointer(&format!("{field}/containsEncryptedSource")),
        Some(&Value::Bool(true)),
        "original encrypted scenario reputation"
    );
    Ok(())
}
