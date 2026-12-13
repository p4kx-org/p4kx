// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::{CatalogOptions, CatalogPublicationMode, build_catalog_from};
use p4kx_extraction::{Archive, DataForgeEntry, Filter};
use p4kx_testkit::{test_key, write_build_manifest};
use serde_json::Value;

use super::{Origins, TestResult, query, retain_original, verify};
use crate::commodity_v3_fixture::{self as source, DcbOrigin};

#[expect(
    dead_code,
    reason = "The source replay uses the independent direct and linked magazine fixture."
)]
#[path = "../it/catalog_ammo_definitions_fixture.rs"]
mod fixture;

#[test]
fn magazine_markers_join_two_original_owners_and_retained_evidence() -> TestResult {
    let (directory, _) = source::open(&fixture::database(1.0), DcbOrigin::Encrypted)?;
    write_build_manifest(
        directory.path(),
        "fixture",
        "1.2.3",
        "456",
        "magazine-witness",
    )?;
    let archive = Archive::open_with_key(directory.path().join("fixture.p4k"), Some(test_key()))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let paths = Filter::new("/scitem/ships/");
    super::super::verify(&archive, &paths)?;
    let [own, linked] = query(&archive, &entry, &forge, &paths)?;
    let mut origins = Origins::default();
    let mut retain = |row| retain_original(&archive, &entry, &forge, row, &mut origins);
    let rows = [retain(&own)?, retain(&linked)?];
    let options = CatalogOptions {
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..source::options()
    };
    let produced = build_catalog_from(&archive, &entry, options.with_full_provenance())?;
    let catalog: Value = serde_json::from_slice(produced.json())?;
    verify(&catalog, &rows)?;
    origins.verify_in_document(&catalog)?;
    Ok(())
}
