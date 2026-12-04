// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_dataforge::query::Query;
use p4kx_testkit::{ArchiveBuilder, TestEntry};
use serde_json::json;

use super::{FieldStatisticsReport, addresses_tests};
use crate::{Archive, DataForgeEntry, ProvenanceMode, SourceInput};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn defaults_match_full_statistics_and_encryption_without_source_references() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", addresses_tests::fixture()).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let observed = archive
        .entries()
        .first()
        .and_then(|entry| archive.observed_entry(entry))
        .ok_or("observed DataForge entry")?;
    let query = Query::parse("from Owner where aIgnored > 0")?;
    for (source, expected) in [
        (SourceInput::ArchiveView(observed), Some(true)),
        (SourceInput::Unknown, None),
    ] {
        let all = FieldStatisticsReport::all(&forge, source)?;
        assert_eq!(
            all.selection_origin.contains_encrypted_source(),
            expected,
            "source lineage"
        );
        compare(
            &all,
            &FieldStatisticsReport::all_with_provenance_mode(&forge, source, ProvenanceMode::Full)?,
        )?;
        compare(
            &FieldStatisticsReport::query(&forge, source, &query)?,
            &FieldStatisticsReport::query_with_provenance_mode(
                &forge,
                source,
                &query,
                ProvenanceMode::Full,
            )?,
        )?;
    }
    Ok(())
}

fn compare(markers: &FieldStatisticsReport<'_>, full: &FieldStatisticsReport<'_>) -> TestResult {
    assert_eq!(
        markers.inventory.provenance_mode(),
        ProvenanceMode::MarkersOnly,
        "shortcut"
    );
    assert_eq!(
        full.inventory.provenance_mode(),
        ProvenanceMode::Full,
        "explicit evidence"
    );
    assert_eq!(markers.inventory.source_count(), 0, "no physical inventory");
    assert_eq!(markers.inventory.use_count(), 0, "no use inventory");
    assert!(
        full.inventory.use_count() > 0,
        "full retains resolvable uses"
    );
    assert_eq!(
        markers.reduction.statistics(),
        full.reduction.statistics(),
        "all values and diagnostics"
    );
    assert_eq!(
        markers.selection_proof, full.selection_proof,
        "same selection"
    );
    assert_eq!(
        markers.selection_attempts,
        [],
        "no detached selection references"
    );
    assert_eq!(markers.root_attempts, [], "no detached root references");
    assert_eq!(
        markers.counters.value_attempts,
        [],
        "no detached failed reads"
    );
    assert_eq!(full.counters.value_attempts.len(), 1, "one malformed array");
    assert!(
        full.fields.iter().any(|row| !row.minimum_uses.is_empty()),
        "winning operands"
    );
    for row in &markers.fields {
        assert_eq!(row.minimum_uses, [], "no detached minimum");
        assert_eq!(row.maximum_uses, [], "no detached maximum");
        assert_eq!(row.attempts, [], "no detached attempts");
    }
    compare_addresses(markers, full)
}

fn compare_addresses(
    markers: &FieldStatisticsReport<'_>,
    full: &FieldStatisticsReport<'_>,
) -> TestResult {
    let marked = markers.addressed_origins(None)?;
    let complete = full.addressed_origins(None)?;
    assert_eq!(marked.ordinals, complete.ordinals, "same output order");
    assert_eq!(
        marked.fields.iter().count(),
        complete.fields.iter().count(),
        "same address count"
    );
    for (path, proof) in complete.fields.iter() {
        let origin = marked
            .fields
            .get(path)
            .ok_or("missing statistics address")?;
        assert_eq!(
            serde_json::to_value(origin)?,
            json!({
                "containsEncryptedSource": proof.contains_encrypted_source()
            }),
            "same immediate marker without detailed coordinates"
        );
    }
    Ok(())
}
