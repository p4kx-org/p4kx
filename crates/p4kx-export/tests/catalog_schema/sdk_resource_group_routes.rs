// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ResourceGroupMembers,
};
use p4kx_export::{CatalogOptions, CatalogPublicationMode};
use p4kx_extraction::{Archive, DataForgeEntry, SourcedValue};
use p4kx_testkit::{ArchiveBuilder, TestEntry};
use schemars::JsonSchema;
use serde::Serialize;

use super::super::{
    RESOURCE_GROUP_MEMBERS, RESOURCE_GROUP_PARENTS, RESOURCE_GROUPS, RESOURCE_TYPES,
};
use super::{Route, TestResult};
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

#[path = "../it/canonical_json.rs"]
mod canonical_json;
#[path = "../it/resource_group_records.rs"]
mod fixture;

pub(super) fn read() -> TestResult<[Route; 4]> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("resource_group_fixture.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(
            r"Data\Game2.dcb",
            fixture::graph().build(),
        ))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let entry = DataForgeEntry::read(&archive)?;
    let mut options = CatalogOptions::new(UNIX_EPOCH);
    options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    let catalog = FixtureCatalogs::build(&archive, &entry, options)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    let all = CatalogRecordSelection::All;
    let (groups, members, target) =
        parsed.with_resource_groups(all, None, |snapshot| -> TestResult<_> {
            assert_marker_inventory(snapshot.source_inventory());
            Ok((
                witness(RESOURCE_GROUPS, snapshot.definitions(), &catalog)?,
                witness(RESOURCE_GROUP_MEMBERS, snapshot.members(), &catalog)?,
                member_target(snapshot.members())?,
            ))
        })??;
    let parents = parsed.with_resource_group_parents(all, None, |snapshot| {
        assert_marker_inventory(snapshot.source_inventory());
        witness(RESOURCE_GROUP_PARENTS, snapshot.rows(), &catalog)
    })??;
    let resource = parsed.with_resource_types(
        CatalogRecordSelection::RecordIndex(target),
        None,
        |snapshot| {
            assert_marker_inventory(snapshot.source_inventory());
            witness(RESOURCE_TYPES, snapshot.rows(), &catalog)
        },
    )??;
    Ok([groups, members, parents, resource])
}

fn member_target(members: &[ResourceGroupMembers]) -> TestResult<u32> {
    let reference = members
        .iter()
        .filter_map(|row| row.resources().value())
        .flatten()
        .find_map(SourcedValue::value)
        .ok_or("the original resource membership reference")?;
    reference
        .target_record_index()
        .value()
        .copied()
        .ok_or_else(|| "the membership reference must have a physical ResourceType target".into())
}

fn witness<Row: JsonSchema + Serialize>(
    dataset: &'static str,
    rows: &[Row],
    catalog: &FixtureCatalogs,
) -> TestResult<Route> {
    let path = format!("{dataset}/rows");
    let expected = catalog
        .markers
        .pointer(&path)
        .ok_or_else(|| format!("missing canonical rows for {dataset}"))?;
    canonical_json::assert_canonical(rows, expected, dataset)?;
    for row in 0..rows.len() {
        catalog.assert_row_sources(&format!("{path}/{row}"))?;
    }
    Route::queried_rows(dataset, rows, None)
}
