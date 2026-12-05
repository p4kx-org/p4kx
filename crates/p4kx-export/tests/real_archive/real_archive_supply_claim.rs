// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Bind one complete cargo or supply query to its ordered marker rows and installed Build.

use std::env;

use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_export::catalog_queries::equipment::EquipmentSnapshot;
use p4kx_extraction::{Archive, Build};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use crate::real_archive_catalog_table_parity::{self as parity, TestResult};
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification;

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct Claim(Value);

impl Claim {
    pub(crate) fn observe<Row: Serialize, Dependencies>(
        dataset: &str,
        build: Option<&Build>,
        snapshot: &EquipmentSnapshot<'_, Row, Dependencies>,
    ) -> TestResult<Self> {
        let build = build.ok_or("missing installed supply Build")?;
        parity::require_marker_inventory(snapshot.source_inventory())?;
        let coverage = snapshot.coverage();
        if snapshot.build() != Some(build)
            || !matches!(snapshot.availability(), DatasetAvailability::Available)
            || !coverage.unreadable_headers.is_empty()
            || !coverage.unreadable_bodies.is_empty()
            || !coverage.incomplete_fields.is_empty()
        {
            return Err(
                format!("{dataset}: mismatched Build or incomplete supply coverage").into(),
            );
        }
        Self::ordered(
            dataset,
            [
                build.change_number(),
                build.version(),
                build.branch(),
                build.build_id(),
            ],
            coverage.skipped_leftovers,
            snapshot.rows(),
        )
    }

    fn ordered(
        dataset: &str,
        build: [&str; 4],
        skipped: usize,
        rows: &[impl Serialize],
    ) -> TestResult<Self> {
        if rows.is_empty() || build.iter().any(|part| part.trim().is_empty()) {
            return Err(format!("{dataset}: expected rows and a complete Build identity").into());
        }
        let mut digest = Sha256::new();
        for row in rows {
            digest.update(parity::fingerprint(parity::wire_row(row)?)?);
        }
        Ok(Self(json!({
            "dataset": dataset,
            "build": build,
            "availability": DatasetAvailability::Available,
            "rows": rows.len(),
            "skippedLeftovers": skipped,
            "markerSha256": parity::hex_digest(digest.finalize().into())?,
        })))
    }

    pub(crate) fn report(&self) {
        real_archive_verification::print_line(&format!("supplyMarkerExpected={}", self.0));
    }

    fn verify(&self, path: &str, expected: &Value) -> TestResult {
        if self.0.get("dataset").and_then(Value::as_str) != Some(path) || self.0 != *expected {
            return Err(format!("{path}: cold supply scope or ordered marker rows differ").into());
        }
        Ok(())
    }
}

pub(crate) fn cold(query: impl FnOnce(&Archive, &str) -> TestResult<Claim>) -> TestResult {
    let dataset = env::var("P4KX_SUPPLY_COLD_DATASET")?;
    let expected: Value = serde_json::from_str(&env::var("P4KX_SUPPLY_MARKER_EXPECTED")?)?;
    equipment_input::with_archive(|archive| query(archive, &dataset)?.verify(&dataset, &expected))?;
    real_archive_verification::print_line(&format!("supplyMarkerVerified={expected}"));
    Ok(())
}

pub(crate) fn fixture(
    database: &p4kx_testkit::DataForgeBuilder,
) -> TestResult<(tempfile::TempDir, Archive)> {
    use p4kx_testkit::{ArchiveBuilder, TestEntry, write_build_manifest};

    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    write_build_manifest(directory.path(), "fixture", "1.2.3", "456", "supply")?;
    ArchiveBuilder::new()
        .entry(TestEntry::stored(r"Data\Game2.dcb", database.build()))
        .write_to(&path)?;
    Ok((directory, Archive::open(path)?))
}

#[test]
fn supply_marker_claim_rejects_cross_build_reordering_and_changed_cells() -> TestResult {
    let dataset = "/configurations/fuelTanks";
    let build = ["123", "1.2", "fixture", "id"];
    let first = json!({"ownerRecordIndex":{"value":2}, "componentOrdinal":{"value":0}, "containsEncryptedSource":true});
    let second = json!({"ownerRecordIndex":{"value":2}, "componentOrdinal":{"value":1}, "containsEncryptedSource":null});
    let claim = Claim::ordered(dataset, build, 1, &[&first, &second])?;
    let expected: Value = serde_json::from_str(&claim.0.to_string())?;
    claim.verify(dataset, &expected)?;
    assert!(
        claim
            .verify("/configurations/fuelIntakes", &expected)
            .is_err(),
        "a claim cannot be reused for a different query"
    );
    for (path, replacement) in [
        ("/build/3", json!("other")),
        ("/rows", json!(1)),
        ("/availability", json!("absent")),
        ("/skippedLeftovers", json!(0)),
    ] {
        let mut changed = expected.clone();
        *changed.pointer_mut(path).ok_or("fixture claim field")? = replacement;
        assert!(claim.verify(dataset, &changed).is_err(), "changed {path}");
    }
    let mut marker = second.clone();
    *marker
        .get_mut("containsEncryptedSource")
        .ok_or("fixture marker")? = Value::Bool(false);
    let mut slot = second.clone();
    *slot
        .pointer_mut("/componentOrdinal/value")
        .ok_or("fixture ordinal")? = json!(2);
    for rows in [[&second, &first], [&first, &marker], [&first, &slot]] {
        let changed = Claim::ordered(dataset, build, 1, &rows)?;
        assert!(
            changed.verify(dataset, &expected).is_err(),
            "changed marker sequence"
        );
    }
    let empty: [Value; 0] = [];
    assert!(
        Claim::ordered(dataset, build, 0, &empty).is_err(),
        "empty results cannot establish supply coverage"
    );
    Ok(())
}
