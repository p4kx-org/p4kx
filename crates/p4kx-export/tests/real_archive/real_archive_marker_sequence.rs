// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Bind an isolated marker query to the ordered SDK rows checked against a complete Catalog.

use std::collections::HashSet;
use std::env;

use p4kx_export::ExportEntryCounts;
use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_extraction::{Archive, Build};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use crate::real_archive_catalog_table_parity::{self as parity, TestResult};
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification;

pub(crate) fn matches_text_ids<'text>(
    mut expected: HashSet<&'text str>,
    mut actual: impl Iterator<Item = Option<&'text str>>,
) -> bool {
    actual.all(|id| id.is_some_and(|id| expected.remove(id))) && expected.is_empty()
}

pub(crate) fn identity(build: &Build) -> [&str; 4] {
    [
        build.change_number(),
        build.version(),
        build.branch(),
        build.build_id(),
    ]
}

#[derive(Default)]
pub(crate) struct MarkerSequence {
    digest: Sha256,
    rows: usize,
}

impl MarkerSequence {
    pub(crate) fn from_rows(rows: &[impl Serialize]) -> TestResult<Self> {
        let mut sequence = Self::default();
        for row in rows {
            sequence.observe(row)?;
        }
        Ok(sequence)
    }

    pub(crate) fn observe(&mut self, row: &impl Serialize) -> TestResult {
        self.digest
            .update(parity::fingerprint(parity::wire_row(row)?)?);
        self.rows += 1;
        Ok(())
    }

    pub(crate) fn record_value(
        self,
        dataset: &str,
        build: [&str; 4],
        skipped: usize,
    ) -> TestResult<Value> {
        let mut claim = self.finish(dataset, build, DatasetAvailability::Available)?;
        claim
            .as_object_mut()
            .ok_or("expected a marker object")?
            .insert("skippedLeftovers".into(), Value::from(skipped));
        Ok(claim)
    }

    fn finish(
        self,
        dataset: &str,
        build: [&str; 4],
        availability: DatasetAvailability,
    ) -> TestResult<Value> {
        if build.iter().any(|part| part.trim().is_empty())
            || !matches!(
                (availability, self.rows),
                (DatasetAvailability::Available, 1..) | (DatasetAvailability::Absent, 0)
            )
        {
            return Err(format!("{dataset}: incomplete Build or inconsistent availability").into());
        }
        Ok(json!({
            "dataset": dataset,
            "build": build,
            "availability": availability,
            "rows": self.rows,
            "markerSha256": parity::hex_digest(self.digest.finalize().into())?,
        }))
    }
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct RecordClaim(Value);

impl RecordClaim {
    pub(crate) fn new(
        dataset: &str,
        build: Option<&Build>,
        skipped: usize,
        sequence: MarkerSequence,
    ) -> TestResult<Self> {
        let build = build.ok_or("missing installed Record query Build")?;
        Ok(Self(sequence.record_value(
            dataset,
            identity(build),
            skipped,
        )?))
    }

    pub(crate) fn report(&self) {
        real_archive_verification::print_line(&format!("recordMarkerExpected={}", self.0));
    }
}

pub(crate) fn cold_records(
    dataset: &str,
    query: impl FnOnce(&Archive) -> TestResult<RecordClaim>,
) -> TestResult {
    if env::var("P4KX_RECORD_COLD_DATASET")? != dataset {
        return Err(format!("expected the exact Record dataset {dataset}").into());
    }
    let expected: Value = serde_json::from_str(&env::var("P4KX_RECORD_MARKER_EXPECTED")?)?;
    equipment_input::with_archive(|archive| verify(dataset, &query(archive)?.0, &expected))?;
    real_archive_verification::print_line(&format!("recordMarkerVerified={expected}"));
    Ok(())
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct EntryClaim(Value);

impl EntryClaim {
    pub(crate) fn for_rows(
        dataset: &str,
        build: Option<&Build>,
        availability: DatasetAvailability,
        entries: ExportEntryCounts,
        rows: &[impl Serialize],
    ) -> TestResult<Self> {
        Self::new(
            dataset,
            build,
            availability,
            entries,
            MarkerSequence::from_rows(rows)?,
            rows.len(),
        )
    }

    pub(crate) fn new(
        dataset: &str,
        build: Option<&Build>,
        availability: DatasetAvailability,
        entries: ExportEntryCounts,
        sequence: MarkerSequence,
        expected_rows: usize,
    ) -> TestResult<Self> {
        if sequence.rows != expected_rows {
            return Err(
                format!("{dataset}: observed row count differs from the query summary").into(),
            );
        }
        let build = build.ok_or("missing installed Entry query Build")?;
        let mut claim = sequence.finish(dataset, identity(build), availability)?;
        claim
            .as_object_mut()
            .ok_or("expected a marker object")?
            .insert("entries".into(), serde_json::to_value(entries)?);
        Ok(Self(claim))
    }

    pub(crate) fn report(&self) {
        real_archive_verification::print_line(&format!("entryMarkerExpected={}", self.0));
    }

    fn verify(&self, dataset: &str, expected: &Value) -> TestResult {
        verify(dataset, &self.0, expected)
    }
}

pub(crate) fn verify(dataset: &str, actual: &Value, expected: &Value) -> TestResult {
    if actual.get("dataset").and_then(Value::as_str) != Some(dataset) || actual != expected {
        return Err(format!("{dataset}: cold scope or ordered marker rows differ").into());
    }
    Ok(())
}

pub(crate) fn cold(query: impl FnOnce(&Archive, &str) -> TestResult<EntryClaim>) -> TestResult {
    let dataset = env::var("P4KX_ENTRY_COLD_DATASET")?;
    let expected: Value = serde_json::from_str(&env::var("P4KX_ENTRY_MARKER_EXPECTED")?)?;
    equipment_input::with_archive(|archive| query(archive, &dataset)?.verify(&dataset, &expected))?;
    real_archive_verification::print_line(&format!("entryMarkerVerified={expected}"));
    Ok(())
}

#[test]
fn marker_sequence_keeps_absence_distinct_from_an_incomplete_visit() -> TestResult {
    let build = ["123", "1.0", "fixture", "id"];
    let absent = DatasetAvailability::Absent;
    let available = DatasetAvailability::Available;
    let empty = MarkerSequence::default().finish("/fixture", build, absent)?;
    assert_eq!(
        empty.get("rows"),
        Some(&json!(0)),
        "an absent dataset has no rows"
    );
    assert!(
        MarkerSequence::default()
            .finish("/fixture", build, available)
            .is_err(),
        "an empty visit cannot witness available data"
    );
    assert!(
        MarkerSequence::from_rows(&[1])?
            .finish("/fixture", build, absent)
            .is_err(),
        "an absent dataset cannot contain a row"
    );
    Ok(())
}

#[test]
fn entry_claim_binds_the_visit_summary_and_original_inputs() -> TestResult {
    use p4kx_testkit::{ArchiveBuilder, TestEntry, write_build_manifest};

    let directory = tempfile::tempdir()?;
    write_build_manifest(directory.path(), "fixture", "1.2.3", "456", "entries")?;
    let path = directory.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/example.xml", "<Fixture/>"))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let dataset = "/shops";
    let entries = ExportEntryCounts {
        selected: 2,
        read_successful: 2,
        projected: 1,
        intentionally_skipped: 1,
        ..ExportEntryCounts::default()
    };
    let row = json!({"entryIndex": 1, "containsEncryptedSource": true});
    let available = DatasetAvailability::Available;
    let claim = EntryClaim::for_rows(
        dataset,
        archive.build(),
        available,
        entries,
        std::slice::from_ref(&row),
    )?;
    let expected: Value = serde_json::from_str(&claim.0.to_string())?;
    claim.verify(dataset, &expected)?;
    assert!(
        claim
            .verify("/definitions/shopInventories", &expected)
            .is_err(),
        "wrong route"
    );
    for path in [
        "/entries/selected",
        "/entries/intentionallySkipped",
        "/build/1",
        "/markerSha256",
    ] {
        let mut changed = expected.clone();
        *changed.pointer_mut(path).ok_or("missing fixture field")? = json!(0);
        assert!(claim.verify(dataset, &changed).is_err(), "changed {path}");
    }
    let mut sequence = MarkerSequence::default();
    sequence.observe(&row)?;
    assert!(
        EntryClaim::new(dataset, archive.build(), available, entries, sequence, 2).is_err(),
        "a missing callback must disagree with the terminal count"
    );
    Ok(())
}
