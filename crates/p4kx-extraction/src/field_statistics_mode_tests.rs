// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_dataforge::query::Query;
use p4kx_dataforge::{DataForge, MAX_DISTINCT_VALUES};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestRecord, TestStruct, TestType, TestValue,
};
use serde_json::json;

use super::{FieldStatisticsReport, addresses_tests};
use crate::{Archive, DataForgeEntry, Filter, ProvenanceMode, SourceInput};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn defaults_match_full_statistics_and_encryption_without_source_references() -> TestResult {
    let entry = TestEntry::stored("Data/Game2.dcb", addresses_tests::fixture());
    check_archive(entry, false)?;
    let encrypted = TestEntry::stored("Data/Game2.dcb", addresses_tests::fixture()).encrypted();
    check_archive(encrypted, true)
}

fn check_archive(stored: TestEntry, encrypted: bool) -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    ArchiveBuilder::new().entry(stored).write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let observed = archive
        .entries()
        .first()
        .and_then(|entry| archive.observed_entry(entry))
        .ok_or("observed DataForge entry")?;
    for (source, expected) in [
        (SourceInput::ArchiveView(observed), Some(encrypted)),
        (SourceInput::Unknown, None),
    ] {
        let all = FieldStatisticsReport::all(&forge, source)?;
        assert_eq!(
            all.selection_origin.contains_encrypted_source(),
            expected,
            "source lineage"
        );
        let full =
            FieldStatisticsReport::all_with_provenance_mode(&forge, source, ProvenanceMode::Full)?;
        assert_eq!(full.counters.value_attempts.len(), 1, "one malformed array");
        assert!(
            full.fields.iter().any(|row| !row.minimum_uses.is_empty()),
            "winning operands"
        );
        compare(&all, &full)?;
        compare_addresses(&all, &full, Some(&Filter::parse("zSelected")?))?;
        for text in [
            "from Owner where aIgnored > 0",
            "from Owner where aIgnored < 0",
        ] {
            let query = Query::parse(text)?;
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
    }
    Ok(())
}

#[test]
fn capped_comparisons_keep_the_reduced_witnesses_in_both_modes() -> TestResult {
    let values = (0..=i32::try_from(MAX_DISTINCT_VALUES)?)
        .map(TestValue::Int32)
        .collect();
    let bytes = DataForgeBuilder::new()
        .structure(TestStruct::new("Owner").array("values", TestType::Int32))
        .record(
            TestRecord::new(1, "Owner", "Owner", "owner.xml")
                .value("values", TestValue::Array(values)),
        )
        .build();
    let forge = DataForge::open(&bytes)?;
    let markers = FieldStatisticsReport::all(&forge, SourceInput::Unknown)?;
    let full = super::full::all(&forge)?;
    compare(&markers, &full)?;
    let row = markers.reduction.row(0).ok_or("capped row")?;
    let original = full.reduction.row(0).ok_or("original capped row")?;
    assert!(
        row.statistic().distinct_capped(),
        "the fixture crosses the cap"
    );
    assert_eq!(row.distinct(), original.distinct(), "retained witnesses");
    assert_eq!(row.minimum(), original.minimum(), "minimum operand");
    assert_eq!(row.maximum(), original.maximum(), "maximum operand");
    Ok(())
}

pub(super) fn compare(
    markers: &FieldStatisticsReport<'_>,
    full: &FieldStatisticsReport<'_>,
) -> TestResult {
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
    assert_eq!(
        markers.unresolved_ancestry_positions, full.unresolved_ancestry_positions,
        "ancestry diagnostics"
    );
    assert_eq!(
        markers.unavailable_traversals, full.unavailable_traversals,
        "traversal diagnostics"
    );
    for row in &markers.fields {
        assert_eq!(row.minimum_uses, [], "no detached minimum");
        assert_eq!(row.maximum_uses, [], "no detached maximum");
        assert_eq!(row.attempts, [], "no detached attempts");
    }
    compare_addresses(markers, full, None)
}

fn compare_addresses(
    markers: &FieldStatisticsReport<'_>,
    full: &FieldStatisticsReport<'_>,
    filter: Option<&Filter>,
) -> TestResult {
    let marked = markers.addressed_origins(filter)?;
    let complete = full.addressed_origins(filter)?;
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
            origin.source_set_complete(),
            proof.source_set_complete(),
            "coverage at {path:?}"
        );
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
