// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogOptions;
use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogRecordSelection};
use p4kx_extraction::Archive;
use p4kx_testkit::{self as testkit, ArchiveBuilder, DataForgeBuilder, TestEntry, TestLoadout};
use serde_json::{Value, json};
use std::time::UNIX_EPOCH;

use super::{Route, TestResult};

const DATASET: &str = "/definitions/loadoutAssortments";
const PENDING: &str =
    "Complete Catalog-frame parity and cold SDK resource measurements remain pending.";

pub(super) fn read() -> TestResult<Route> {
    let database = testkit::entity_schema(DataForgeBuilder::new().version(8)).record(
        testkit::assortment_record(
            0x1048,
            "FixtureAssortment",
            &[("Body", vec![TestLoadout::Manual(Vec::new())])],
        ),
    );
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("assortment-routes.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(testkit::test_key()))?;
    let catalog: Value = serde_json::from_slice(
        p4kx_export::build_catalog(
            &archive,
            CatalogOptions::new(UNIX_EPOCH).with_full_provenance(),
        )?
        .json(),
    )?;
    crate::sdk_full_proof::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?
        .with_loadout_assortments(CatalogRecordSelection::All, None, |snapshot| {
            let expected = catalog
                .pointer(DATASET)
                .ok_or("canonical assortment table")?;
            assert_eq!(
                json!({"availability":snapshot.availability,"rows":snapshot.rows}),
                *expected,
                "the registered SDK route emits the same canonical table"
            );
            for row in &snapshot.rows {
                let origin = row.grouped_loadouts.origin();
                assert_eq!(
                    origin.contains_encrypted_source(),
                    Some(true),
                    "the groups identify their encrypted source"
                );
                assert!(
                    origin.source_set_complete(),
                    "the group source set is complete"
                );
                assert!(
                    !origin.source_uses_refs().is_empty(),
                    "the Full profile retains original group references"
                );
            }
            Route::queried_rows(DATASET, &snapshot.rows, PENDING)
        })?
}

#[test]
fn loadout_assortment_sdk_route_has_a_nonempty_canonical_row_schema() -> TestResult {
    let route = read()?;
    assert_eq!(
        route.dataset, DATASET,
        "the route owns the assortment table"
    );
    assert_eq!(
        route.remaining,
        Some(PENDING),
        "the synthetic route keeps the remaining installed evidence explicit"
    );
    Ok(())
}
