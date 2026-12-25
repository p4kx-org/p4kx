// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Physical selection, compatibility inventories and name resolution in the Shop value view.

use std::error::Error;
use std::io;

use p4kx_export::catalog_queries::shops::{
    self, Shop, ShopRegistrySelection, ShopRowVisitSummary, ShopRowsSnapshot, ShopRowsValues,
    ShopVisitValues,
};
use p4kx_export::catalog_queries::{
    ArchiveValuesOnly, CatalogLanguageSelection, CatalogQuerySession, ParsedCatalogQueries,
};
use p4kx_export::{CatalogError, StarmapTraversalBudget};
use p4kx_extraction::{Archive, CancelToken, DataForgeLoadError, EvidenceStatus};
use p4kx_testkit::{ArchiveBuilder, TestEntry};
use serde_json::Value;

use super::{DISTINCT, REGISTRY, Route, TestResult, batch};
use crate::{
    sdk_marker_values, shop_items_fixture, shop_items_rest_fixture, shops_fixture, starmap_fixture,
};

#[test]
fn only_selected_located_shops_require_dataforge() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("located.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(REGISTRY, shops_fixture::registry()))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let [first, _, duplicate] = batch::physical_registry_nodes(&archive)?;
    let missing = ShopRegistrySelection::new(first.entry_index, u32::MAX);
    let values = ArchiveValuesOnly::new(&archive);
    let budget = StarmapTraversalBudget::new();
    let misses = values.read_shops(&[duplicate, missing], budget, None)?;
    assert!(
        misses.rows.iter().all(|row| row.row.is_none()),
        "no admitted rows"
    );
    assert!(
        misses.observations.names.is_none(),
        "no survey for rejected rows"
    );
    assert_eq!(
        misses.observations.duplicate_keys, 1,
        "duplicate location excluded"
    );
    for error in [
        shops::read_shop(&archive, first, budget, None).err(),
        values.read_shop(first, budget, None).err(),
        values.read_shops(&[missing, first], budget, None).err(),
        values
            .visit_shops::<CatalogError>(budget, None, |_| Ok(()))
            .err(),
    ] {
        assert!(
            matches!(error, Some(CatalogError::Load(DataForgeLoadError::Missing))),
            "an admitted location needs DataForge"
        );
    }
    Ok(())
}

#[test]
fn selected_shops_share_reads_and_retain_positions() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = shop_items_fixture::write_archive(folder.path())?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let [first, second, duplicate] = batch::physical_registry_nodes(&archive)?;
    let wrong = ShopRegistrySelection::new(u32::MAX, second.node_index);
    let absent = ShopRegistrySelection::new(first.entry_index, u32::MAX);
    let selections = [second, first, wrong, duplicate, first, absent];
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let budget = StarmapTraversalBudget::new();
    let checked = parsed.read_shops(&selections, budget, None)?;
    let reused = parsed.values_only().read_shops(&selections, budget, None)?;
    check_batch(&checked, &reused)?;
    let direct = ArchiveValuesOnly::new(&archive).read_shops(&selections, budget, None)?;
    check_batch(&checked, &direct)?;
    missing_positions(&parsed, &[wrong, duplicate, absent])
}

fn check_batch(checked: &ShopRowsSnapshot, selected: &ShopRowsValues) -> TestResult {
    assert_eq!(
        selected.observations.inventory_payloads, 1,
        "one read for a repeated target"
    );
    assert!(
        matches!(selected.evidence, EvidenceStatus::Unassessed),
        "explicit batch status"
    );
    assert!(
        selected.observations.names.is_some(),
        "shared physical name survey"
    );
    assert_eq!(
        selected.observations.duplicate_keys, 1,
        "global duplicate key"
    );
    assert_eq!(
        selected.observations.malformed_rows, 1,
        "global malformed row"
    );
    assert_eq!(selected.build, checked.build, "Archive build");
    assert_eq!(
        selected.rows.len(),
        checked.rows.len(),
        "all requested positions"
    );
    for (row, expected) in selected.rows.iter().zip(&checked.rows) {
        assert_eq!(row.selection, expected.selection, "physical position");
        assert!(
            matches!(row.evidence, EvidenceStatus::Unassessed),
            "detached row status"
        );
        assert_eq!(
            serde_json::to_value(selected.availability)?,
            serde_json::to_value(expected.availability)?,
            "registry availability"
        );
        sdk_marker_values::check(expected.row.as_slice(), row.row.as_slice())?;
    }
    Ok(())
}

fn missing_positions(
    parsed: &ParsedCatalogQueries<'_>,
    positions: &[ShopRegistrySelection],
) -> TestResult {
    let values = parsed.values_only();
    let budget = StarmapTraversalBudget::new();
    let empty = values.read_shops(&[], budget, None)?;
    assert!(
        empty.rows.is_empty() && empty.availability.is_none(),
        "no registry for an empty batch"
    );
    let misses = values.read_shops(positions, budget, None)?;
    assert!(
        misses.rows.iter().all(|position| position.row.is_none()),
        "only the first eligible key wins"
    );
    assert!(
        misses.observations.names.is_none(),
        "no name survey for absent positions"
    );
    assert_eq!(
        misses.observations.inventory_payloads, 0,
        "no inventory read for misses"
    );
    Ok(())
}

#[test]
fn inventory_values_use_the_last_physical_file_and_preserve_json_failures() -> TestResult {
    const PATH: &str = "Data/Scripts/ShopInventories/Inv_Clothing_City.json";
    let item = shop_items_rest_fixture::ITEM_B;
    for body in [
        format!(r#"[null,[{{"ID":{{"ID":["{item}","{item}"]}}}}]]"#),
        format!(r#"{{"Inventory":[{{"ID":null,"ID":null}},{{"ID":{{"ID":["{item}"]}}}}]}}"#),
        r#"{"Inventory":[],"Inventory":[]}"#.to_owned(),
        String::new(),
    ] {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("physical.p4k");
        shop_items_rest_fixture::builder()
            .entry(TestEntry::stored(PATH, body.as_bytes()))
            .write_to(&path)?;
        let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
        let [_, second, _] = batch::physical_registry_nodes(&archive)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let budget = StarmapTraversalBudget::new();
        let checked = parsed.read_shop(second, budget, None)?;
        let values = parsed.values_only().read_shop(second, budget, None)?;
        assert_eq!(values.selection, second, "physical registry node");
        assert!(
            matches!(values.evidence, EvidenceStatus::Unassessed),
            "explicit row status"
        );
        assert_eq!(
            values.observations.inventory_payloads, 1,
            "one winning inventory"
        );
        assert_eq!(
            values.observations.entries, checked.coverage.entries,
            "selected failures"
        );
        sdk_marker_values::check(checked.row.as_slice(), values.row.as_slice())?;
        let row = values.row.ok_or("selected clothing shop")?;
        if body.contains(item) {
            let ids = row
                .item_guids
                .value()
                .ok_or("positional or surviving identifier")?;
            let [id] = ids.as_slice() else {
                return Err("one normalized identifier".into());
            };
            assert_eq!(
                id.value().map(String::as_str),
                Some(item),
                "last physical inventory wins"
            );
        } else {
            assert!(
                row.item_guids.value().is_none(),
                "no fallback to an earlier file"
            );
        }
    }
    Ok(())
}

fn visit_parity(
    archive: &Archive,
    parsed: &ParsedCatalogQueries<'_>,
    budget: StarmapTraversalBudget,
) -> TestResult {
    let collect = |rows: &mut Vec<Value>, shop: &Shop| -> TestResult {
        rows.push(serde_json::to_value(shop)?);
        Ok(())
    };
    let mut checked = Vec::new();
    let expected = parsed.visit_shops(budget, None, |shop| collect(&mut checked, shop))?;
    let mut rows = Vec::new();
    let reused = parsed
        .values_only()
        .visit_shops(budget, None, |shop| collect(&mut rows, shop))?;
    check_visit(&expected, &checked, &reused, &rows)?;
    rows.clear();
    let direct = ArchiveValuesOnly::new(archive)
        .visit_shops(budget, None, |shop| collect(&mut rows, shop))?;
    check_visit(&expected, &checked, &direct, &rows)
}

fn check_visit(
    expected: &ShopRowVisitSummary,
    checked: &[Value],
    actual: &ShopVisitValues,
    rows: &[Value],
) -> TestResult {
    assert_eq!(actual.build, expected.build, "Archive build");
    assert!(
        matches!(actual.evidence, EvidenceStatus::Unassessed),
        "explicit visit status"
    );
    assert_eq!(actual.row_count, expected.row_count, "same number of rows");
    assert_eq!(actual.row_count, rows.len(), "one visit per canonical row");
    assert_eq!(
        serde_json::to_value(actual.availability)?,
        serde_json::to_value(expected.availability)?,
        "registry availability"
    );
    assert_eq!(
        actual.observations.entries, expected.coverage.entries,
        "physical operation counts"
    );
    assert_eq!(
        actual.observations.inventory_payloads, expected.coverage.inventory_payloads,
        "inventory selection"
    );
    assert_eq!(
        actual.observations.names.is_some(),
        expected.coverage.names.is_some(),
        "same survey demand"
    );
    if let (Some(observed), Some(names)) = (&actual.observations.names, &expected.coverage.names) {
        assert_eq!(
            observed.unreadable_headers, names.records.unreadable_headers,
            "header failures"
        );
        assert_eq!(
            observed.unreadable_bodies, names.records.unreadable_bodies,
            "body failures"
        );
        assert_eq!(
            observed.skipped_leftovers, names.records.skipped_leftovers,
            "leftover policy"
        );
        assert_eq!(
            actual.observations.interrupted_placements, !names.routes_complete,
            "placement interruptions"
        );
    }
    sdk_marker_values::check(checked, rows)
}

#[test]
fn visits_keep_names_aliases_unreadable_inputs_and_traversal_limits() -> TestResult {
    for (alias, unreadable, route) in [
        (Some(starmap_fixture::PLANET), false, Route::Plain),
        (Some(DISTINCT), false, Route::Plain),
        (Some(DISTINCT), true, Route::Plain),
        (None, false, Route::UnreadableChild),
        (None, false, Route::MissingChild),
    ] {
        let folder = tempfile::tempdir()?;
        let path = super::archive(folder.path(), alias, unreadable, route)?;
        let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        visit_parity(&archive, &parsed, StarmapTraversalBudget::new())?;
    }
    let folder = tempfile::tempdir()?;
    let path = shop_items_fixture::write_archive(folder.path())?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let budget = StarmapTraversalBudget::new();
    for limit in [
        budget,
        budget.with_source_children(1),
        budget.with_placed_children_per_system(0),
    ] {
        visit_parity(&archive, &parsed, limit)?;
    }
    Ok(())
}

#[test]
fn missing_invalid_and_empty_registries_are_distinct() -> TestResult {
    for registry in [None, Some("not XML"), Some("<BackupData/>")] {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("registry.p4k");
        let mut builder = ArchiveBuilder::new().entry(TestEntry::stored(
            "Data/Game2.dcb",
            starmap_fixture::database().build(),
        ));
        if let Some(registry) = registry {
            builder = builder.entry(TestEntry::stored(REGISTRY, registry));
        }
        builder.write_to(&path)?;
        let archive = Archive::open(path)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        visit_parity(
            &archive,
            &session.parsed(None)?,
            StarmapTraversalBudget::new(),
        )?;
    }
    Ok(())
}

#[test]
fn shop_values_stop_at_consumer_error_or_cancellation() -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = shop_items_fixture::write_archive(folder.path())?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let [first, _, _] = batch::physical_registry_nodes(&archive)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let budget = StarmapTraversalBudget::new();
    let mut calls = 0;
    let stopped = values.visit_shops::<Box<dyn Error>>(budget, None, |_| {
        calls += 1;
        Err(io::Error::other("stop").into())
    });
    let Err(error) = stopped else {
        return Err("expected consumer error".into());
    };
    assert_eq!(error.to_string(), "stop", "original visitor error");
    assert_eq!(calls, 1, "first failure stops the visit");
    let cancel = CancelToken::new();
    calls = 0;
    let cancelled = values.visit_shops::<CatalogError>(budget, Some(&cancel), |_| {
        calls += 1;
        cancel.cancel();
        Ok(())
    });
    assert!(
        matches!(cancelled, Err(CatalogError::Cancelled)),
        "callback cancellation"
    );
    assert_eq!(calls, 1, "no later callbacks");
    let one = values.read_shop(first, budget, Some(&cancel));
    let empty = values.read_shops(&[], budget, Some(&cancel));
    assert!(
        matches!(one, Err(CatalogError::Cancelled)),
        "single selection"
    );
    assert!(
        matches!(empty, Err(CatalogError::Cancelled)),
        "empty selection"
    );
    Ok(())
}
