// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Direct Shop queries over a registry without locations or DataForge.

use std::io;
use std::path::Path;

use p4kx_export::catalog_queries::shops::{self, ShopRegistrySelection};
use p4kx_export::catalog_queries::{ArchiveValuesOnly, DatasetAvailability};
use p4kx_export::{CatalogError, StarmapTraversalBudget};
use p4kx_extraction::{Archive, CancelToken, EvidenceStatus};
use p4kx_testkit::{ArchiveBuilder, TestEntry};
use roxmltree::Document;

use super::{CASES, REGISTRY, TestResult};
use crate::sdk_marker_values;

fn registry_only(folder: &Path) -> TestResult<(Archive, ShopRegistrySelection)> {
    let path = folder.join("registry.p4k");
    let xml = super::registry();
    ArchiveBuilder::new()
        .entry(TestEntry::stored(REGISTRY, xml.as_bytes()))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let entry = p4kx_extraction::find_entry(&archive, REGISTRY).ok_or("registry Entry")?;
    let document = Document::parse(&xml)?;
    let first = document
        .descendants()
        .find(|node| node.has_tag_name("ShopBackup"))
        .ok_or("first ShopBackup")?;
    let selection = ShopRegistrySelection::new(u32::try_from(entry.index())?, first.id().get());
    Ok((archive, selection))
}

#[test]
fn unlocated_shops_preserve_rows_misses_and_repeats_without_dataforge() -> TestResult {
    let folder = tempfile::tempdir()?;
    let (archive, first) = registry_only(folder.path())?;
    let values = ArchiveValuesOnly::new(&archive);
    let budget = StarmapTraversalBudget::new();
    let expected = shops::read_shop(&archive, first, budget, None)?;
    let single = values.read_shop(first, budget, None)?;
    assert!(
        matches!(single.evidence, EvidenceStatus::Unassessed),
        "row evidence"
    );
    assert!(single.row.is_some(), "unlocated Shop admitted");
    assert!(single.observations.names.is_none(), "no location survey");
    sdk_marker_values::check(expected.row.as_slice(), single.row.as_slice())?;

    let missing = ShopRegistrySelection::new(first.entry_index, u32::MAX);
    let selections = [first, missing, first];
    let batch = values.read_shops(&selections, budget, None)?;
    assert!(
        matches!(batch.availability, Some(DatasetAvailability::Available)),
        "registry found"
    );
    assert!(
        matches!(batch.evidence, EvidenceStatus::Unassessed),
        "batch evidence"
    );
    assert_eq!(
        batch.observations.entries, single.observations.entries,
        "shared registry read"
    );
    assert_eq!(batch.rows.len(), selections.len(), "one result per request");
    for (row, selection) in batch.rows.iter().zip(selections) {
        assert_eq!(row.selection, selection, "physical selection");
        assert!(
            matches!(row.evidence, EvidenceStatus::Unassessed),
            "position evidence"
        );
        if selection == missing {
            assert!(row.row.is_none(), "missing position");
        } else {
            sdk_marker_values::check(expected.row.as_slice(), row.row.as_slice())?;
        }
    }
    let empty = values.read_shops(&[], budget, None)?;
    assert!(
        empty.rows.is_empty() && empty.availability.is_none(),
        "empty request"
    );
    assert_eq!(empty.observations.entries.selected, 0, "registry skipped");
    Ok(())
}

#[test]
fn unlocated_visits_keep_canonical_order_and_report_duplicates() -> TestResult {
    let folder = tempfile::tempdir()?;
    let (archive, _) = registry_only(folder.path())?;
    let values = ArchiveValuesOnly::new(&archive);
    let mut visited = 0;
    let summary =
        values.visit_shops(StarmapTraversalBudget::new(), None, |shop| -> TestResult {
            assert_eq!(
                shop.registry.key.value(),
                Some(&super::key(visited)),
                "canonical key"
            );
            visited += 1;
            Ok(())
        })?;
    assert!(
        matches!(summary.evidence, EvidenceStatus::Unassessed),
        "visitor evidence"
    );
    assert_eq!(summary.row_count, CASES.len(), "all canonical keys");
    assert_eq!(visited, summary.row_count, "one callback per key");
    assert_eq!(summary.observations.duplicate_keys, 1, "duplicate excluded");
    assert!(summary.observations.names.is_none(), "no location survey");
    Ok(())
}

#[test]
fn archive_shop_reads_preserve_consumer_errors_and_cancellation() -> TestResult {
    let folder = tempfile::tempdir()?;
    let (archive, first) = registry_only(folder.path())?;
    let values = ArchiveValuesOnly::new(&archive);
    let budget = StarmapTraversalBudget::new();
    let mut calls = 0;
    let stopped = values.visit_shops(budget, None, |_| -> TestResult {
        calls += 1;
        Err(io::Error::other("stop").into())
    });
    let error = stopped.err().ok_or("expected visitor error")?;
    assert_eq!(error.to_string(), "stop", "original visitor error");
    assert_eq!(calls, 1, "no callback after an error");

    let cancel = CancelToken::new();
    let cancelled = values.visit_shops::<CatalogError>(budget, Some(&cancel), |_| {
        cancel.cancel();
        Ok(())
    });
    assert!(
        matches!(cancelled, Err(CatalogError::Cancelled)),
        "callback cancellation"
    );
    assert!(
        matches!(
            values.read_shop(first, budget, Some(&cancel)),
            Err(CatalogError::Cancelled)
        ),
        "cancelled lookup"
    );
    assert!(
        matches!(
            values.read_shops(&[], budget, Some(&cancel)),
            Err(CatalogError::Cancelled)
        ),
        "cancelled empty batch"
    );
    Ok(())
}

#[test]
fn archive_shop_reads_detect_build_changes_during_and_before_projection() -> TestResult {
    let folder = tempfile::tempdir()?;
    let manifest = |build| {
        p4kx_testkit::write_build_manifest(folder.path(), "test-main", "5.0.0", build, "fixture")
    };
    manifest("12345")?;
    let (archive, _) = registry_only(folder.path())?;
    let values = ArchiveValuesOnly::new(&archive);
    let budget = StarmapTraversalBudget::new();
    let result = values.visit_shops(budget, None, |_| -> TestResult {
        manifest("12346")?;
        Err(io::Error::other("stop").into())
    });
    let error = result.err().ok_or("expected Archive change")?;
    assert!(
        matches!(
            error.downcast_ref::<CatalogError>(),
            Some(CatalogError::ArchiveChanged(_))
        ),
        "a build change takes precedence over a visitor error"
    );
    assert!(
        matches!(
            values.read_shops(&[], budget, None),
            Err(CatalogError::ArchiveChanged(_))
        ),
        "even an empty batch checks the Archive"
    );
    Ok(())
}
