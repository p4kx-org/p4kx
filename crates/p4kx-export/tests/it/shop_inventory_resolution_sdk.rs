// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::ArchiveValuesOnly;
use p4kx_export::catalog_queries::shops::{
    InventoryCandidate, ResolutionStatus, ShopInventoryResolutionSnapshot, ShopResolutionSelection,
    read_shop_inventory_resolutions,
};
use p4kx_export::{CatalogError, CatalogOptions, CatalogPublicationMode, build_catalog};
use p4kx_extraction::{Archive, CancelToken, EvidenceStatus};
use p4kx_testkit::{ArchiveBuilder, TestEntry};
use serde_json::Value;

use super::{CASES, PREFAB, REGISTRY, TestResult, key, prefab, registry};
use crate::health_origin_assertions as health;
use crate::marker_projection::project_full_value;
use crate::sdk_marker_values;

const TABLE: &str = "/declarations/shopInventoryResolution";

fn compare_values(
    archive: &Archive,
    selection: ShopResolutionSelection<'_>,
    checked: &ShopInventoryResolutionSnapshot,
) -> TestResult {
    let values =
        ArchiveValuesOnly::new(archive).read_shop_inventory_resolutions(selection, None)?;
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "query status"
    );
    assert_eq!(values.build, checked.build, "original build");
    assert_eq!(
        values.entries, checked.coverage.entries,
        "observed operations"
    );
    assert_eq!(
        values.inventory_payloads,
        checked
            .coverage
            .discovery
            .as_ref()
            .map(|search| search.inventory_payloads),
        "targeted inventory reads"
    );
    assert_eq!(
        serde_json::to_value(values.availability)?,
        serde_json::to_value(checked.availability)?,
        "registry availability"
    );
    sdk_marker_values::check(&checked.rows, &values.rows)
}

#[test]
fn resolution_values_preserve_competing_and_unresolved_candidates() -> TestResult {
    let (_folder, archive) = super::archive()?;
    let all = ShopResolutionSelection::All;
    compare_values(
        &archive,
        all,
        &read_shop_inventory_resolutions(&archive, all, None)?,
    )?;
    for index in 0..=CASES.len() {
        let key = key(index);
        let selection = ShopResolutionSelection::Key(&key);
        let checked = read_shop_inventory_resolutions(&archive, selection, None)?;
        compare_values(&archive, selection, &checked)?;
    }
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(
        matches!(
            ArchiveValuesOnly::new(&archive).read_shop_inventory_resolutions(all, Some(&cancel)),
            Err(CatalogError::Cancelled)
        ),
        "cancelled before discovery"
    );
    Ok(())
}

#[test]
fn resolution_values_keep_rejected_paths_and_empty_sources_without_dataforge() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("offline.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(REGISTRY, registry()))
        .entry(TestEntry::stored(PREFAB, prefab(Some("private.csv"))))
        .entry(TestEntry::stored(super::RESOLVED_PATHS[0], Vec::new()))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let key = key(0);
    let selection = ShopResolutionSelection::Key(&key);
    let checked = read_shop_inventory_resolutions(&archive, selection, None)?;
    let [row] = checked.rows.as_slice() else {
        return Err("selected placement".into());
    };
    assert_eq!(
        row.status().value(),
        Some(&ResolutionStatus::EmptySource),
        "empty file"
    );
    assert!(
        row.candidates()
            .value()
            .is_some_and(|candidates| candidates.iter().any(|candidate| matches!(
                candidate.value(),
                Some(InventoryCandidate::Rejected { .. })
            ))),
        "protected rejected path"
    );
    compare_values(&archive, selection, &checked)
}

#[test]
fn scoped_rows_match_canonical_shop_outcomes_and_field_markers() -> TestResult {
    let (_folder, archive) = super::archive()?;
    let mut options = CatalogOptions::new(UNIX_EPOCH);
    options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    let built = build_catalog(&archive, options.with_full_provenance())?;
    assert_eq!(
        built.summary().shops().duplicate,
        1,
        "the fixture contains two valid rows for the same normalized registry key"
    );
    let catalog: Value = serde_json::from_slice(built.json())?;
    let first = health::rows(&catalog, "/shops")?
        .iter()
        .find(|shop| shop["key"]["value"] == key(0))
        .ok_or("first valid registry row")?;
    assert_eq!(
        first["registryName"]["value"], "resolved",
        "XML admission keeps the first valid row"
    );
    let table = health::at(&catalog, TABLE)?;
    let snapshot = read_shop_inventory_resolutions(&archive, ShopResolutionSelection::All, None)?;
    health::closure(&catalog)?;
    assert_eq!(
        snapshot.rows.len(),
        CASES.len(),
        "all admitted registry rows survive"
    );
    assert_eq!(
        serde_json::to_value(snapshot.availability)?,
        table["availability"],
        "selection preserves canonical table availability"
    );
    let mut expected = table["rows"].clone();
    project_full_value(&mut expected)?;
    assert_eq!(
        serde_json::to_value(&snapshot.rows)?,
        expected,
        "all rows retain exact canonical values, markers and order"
    );
    assert_eq!(
        (
            snapshot.source_inventory.use_count(),
            snapshot.source_inventory.source_count()
        ),
        (0, 0),
        "the resolution query retains no contributor inventory"
    );
    assert_all_discovery(&snapshot)
}

fn assert_all_discovery(snapshot: &ShopInventoryResolutionSnapshot) -> TestResult {
    let discovery = snapshot
        .coverage
        .discovery
        .as_ref()
        .ok_or("actual scoped discovery")?;
    assert!(
        snapshot.coverage.registry_complete,
        "registry rows are fully admitted"
    );
    assert_eq!(
        discovery.inventory_payloads, 2,
        "only the unique configured resolved and unreadable files require a body"
    );
    assert!(
        discovery.inventory_directory.source_set_complete(),
        "directory survey is proven"
    );
    Ok(())
}

#[test]
fn key_scope_keeps_missing_and_unreadable_outcomes_distinct() -> TestResult {
    let (_folder, archive) = super::archive()?;
    for (index, status, payloads) in [
        (3, ResolutionStatus::Missing, 0),
        (4, ResolutionStatus::Unreadable, 1),
    ] {
        let key = key(index);
        let snapshot =
            read_shop_inventory_resolutions(&archive, ShopResolutionSelection::Key(&key), None)?;
        let [row] = snapshot.rows.as_slice() else {
            return Err("one exact registry key".into());
        };
        assert_eq!(
            row.shop_key().value(),
            Some(&key),
            "matching full registry chain"
        );
        assert_eq!(
            row.status().value(),
            Some(&status),
            "the actual failure state is typed"
        );
        let discovery = snapshot
            .coverage
            .discovery
            .ok_or("target discovery attempted")?;
        assert_eq!(
            discovery.inventory_payloads, payloads,
            "scope only attempts this body"
        );
        assert!(
            snapshot.coverage.entries.failed_dependencies > 0,
            "failed dependencies remain visible independently of direct shop compatibility"
        );
    }
    let absent = read_shop_inventory_resolutions(
        &archive,
        ShopResolutionSelection::Key("not-a-registry-key"),
        None,
    )?;
    assert!(
        absent.rows.is_empty(),
        "no unrelated placements are returned"
    );
    assert!(
        absent.coverage.discovery.is_none(),
        "no declarations required for an absent key"
    );
    assert!(
        absent.coverage.registry_complete,
        "the unsuccessful lookup scanned the registry"
    );
    Ok(())
}

#[test]
fn unreadable_declarations_keep_the_selected_scope_incomplete_without_dataforge() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("shop-resolution.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(REGISTRY, registry()))
        .entry(TestEntry::stored(PREFAB, prefab(None)).encrypted())
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let key = key(0);
    let snapshot =
        read_shop_inventory_resolutions(&archive, ShopResolutionSelection::Key(&key), None)?;
    compare_values(&archive, ShopResolutionSelection::Key(&key), &snapshot)?;
    let [row] = snapshot.rows.as_slice() else {
        return Err("archive-only registry row".into());
    };
    let discovery = snapshot
        .coverage
        .discovery
        .ok_or("global declaration search")?;
    assert!(
        !discovery.declarations_complete,
        "an inaccessible declaration could match this key"
    );
    assert_eq!(
        discovery.inventory_payloads, 0,
        "an unreadable declaration grants no target"
    );
    assert_eq!(
        row.status().value(),
        Some(&ResolutionStatus::Unscanned),
        "absence is unproven"
    );
    assert!(
        !row.status().origin().source_set_complete(),
        "surviving evidence is partial"
    );
    assert!(
        snapshot.coverage.entries.failed_dependencies > 0,
        "actual failure is retained"
    );
    Ok(())
}

pub(super) fn assert_physical_duplicate_scope(
    archive: &Archive,
    canonical: &Value,
    key: &str,
) -> TestResult {
    let snapshot =
        read_shop_inventory_resolutions(archive, ShopResolutionSelection::Key(key), None)?;
    compare_values(archive, ShopResolutionSelection::Key(key), &snapshot)?;
    let [row] = snapshot.rows.as_slice() else {
        return Err("one requested registry key".into());
    };
    assert_eq!(
        row.status().value(),
        Some(&ResolutionStatus::Ambiguous),
        "compatible legacy item selection cannot choose the physical resolution target"
    );
    assert_eq!(
        row.physical_targets().value().map(Vec::len),
        Some(2),
        "both physical identities"
    );
    let candidates = row
        .candidates()
        .value()
        .ok_or("sourced declaration candidates")?;
    let [candidate] = candidates.as_slice() else {
        return Err("one declared inventory path".into());
    };
    assert!(
        matches!(candidate.value(), Some(InventoryCandidate::File { stem, .. })
            if stem.value().is_some_and(|value| value == "inv_commex")),
        "the actual declaration can be inspected through the typed API"
    );
    assert_eq!(
        snapshot
            .coverage
            .discovery
            .as_ref()
            .ok_or("actual search")?
            .inventory_payloads,
        0,
        "duplicate directory entries are ambiguous without reading either body"
    );
    let mut expected = canonical.clone();
    project_full_value(&mut expected)?;
    assert_eq!(
        serde_json::to_value(row)?,
        expected,
        "the scoped physical row and its markers agree with the normal producer"
    );
    Ok(())
}
