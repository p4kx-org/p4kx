// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use p4kx_export::{CatalogOptions, CatalogPublicationMode, build_catalog};
use p4kx_extraction::Archive;
use p4kx_testkit::{test_key, write_build_manifest};
use serde_json::Value;

use super::{FAMILIES, TestResult};
use crate::commodity_v3_fixture::{self as source, DcbOrigin};
use crate::real_archive_catalog_table_parity::{Origins, project_full_value};

#[path = "../catalog_schema/sdk_ordnance_fixture.rs"]
mod fixture;

#[test]
fn ordnance_markers_preserve_missile_slots_and_explosion_roots() -> TestResult {
    let (storage, _) = source::open(&fixture::database(), DcbOrigin::Encrypted)?;
    write_build_manifest(
        storage.path(),
        "fixture",
        "1.2.3",
        "456",
        "ordnance-witness",
    )?;
    let archive = Archive::open_with_key(storage.path().join("fixture.p4k"), Some(test_key()))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let options = CatalogOptions {
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..source::options()
    };
    let written = build_catalog(&archive, options.with_full_provenance())?;
    let full: Value = serde_json::from_slice(written.json())?;
    let mut origins = Origins::default();
    for family in FAMILIES {
        assert!(
            family.query(&archive, &parsed, false)?.is_none(),
            "cold validation retains no table"
        );
        let fields = family
            .query(&archive, &parsed, true)?
            .ok_or("retained public marker rows")?;
        let path = family.path();
        let originals = full
            .pointer(&format!("{path}/rows"))
            .and_then(Value::as_array)
            .ok_or("original ordnance rows")?;
        assert!(!originals.is_empty(), "the fixture covers {path}");
        origins.extend_export_document(&full, originals)?;
        let mut projected = originals.clone();
        for row in &mut projected {
            project_full_value(row)?;
        }
        assert_eq!(fields.rows(), projected, "ordered marker rows for {path}");
    }
    origins.verify_in_document(&full)?;
    Ok(())
}
