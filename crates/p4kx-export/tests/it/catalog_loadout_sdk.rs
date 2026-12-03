// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_export::catalog_queries::equipment::{AlignmentRole, LoadoutOwnerKind, LoadoutSnapshot};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_export::{CatalogError, build_catalog};
use p4kx_extraction::{Archive, CancelToken, DataForgeEntry, Guid};
use serde_json::Value;

use crate::commodity_v3_fixture::TestResult;
use crate::health_origin_assertions as origin;
use crate::loadouts_fixture::{self, ALPHA, EMPTY_LOADOUT};
use crate::loadouts_support;
use crate::sdk_fixture_catalogs::assert_marker_inventory;
use crate::sdk_fixture_languages::NO_LANGUAGES;

#[test]
fn port_fields_keep_the_same_values_and_immediate_markers_in_both_profiles() -> TestResult {
    let (_folder, archive) = fixture()?;
    let full: Value = serde_json::from_slice(
        build_catalog(
            &archive,
            loadouts_support::options(None).with_full_provenance(),
        )?
        .json(),
    )?;
    let markers: Value =
        serde_json::from_slice(build_catalog(&archive, &loadouts_support::options(None))?.json())?;
    let marker_catalog = origin::at(&markers, "/catalog")?;
    let snapshot =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?
            .read_loadouts(CatalogRecordSelection::All, None)?;
    assert_eq!(
        serde_json::to_value(&snapshot.rows)?,
        marker_catalog["loadouts"],
        "materializing every owner preserves the canonical marker-only wire rows"
    );
    assert_marker_inventory(&snapshot.source_inventory);
    origin::closure(&full)?;
    let full_ship = loadouts_support::loadout(&full, ALPHA)?;
    let marker_ship = loadouts_support::loadout(marker_catalog, ALPHA)?;
    let full_turret = loadouts_support::port(&full_ship["ports"], "hardpoint_turret")?;
    let marker_turret = loadouts_support::port(&marker_ship["ports"], "hardpoint_turret")?;
    compare_port_markers(&full, full_turret, marker_turret)?;
    let full_visibility = origin::uses(&full, &full_turret["visibility"])?;
    assert!(
        full_visibility
            .iter()
            .any(|used| used["role"] == "conversion"
                && used.pointer("/location/field").and_then(Value::as_str) == Some("flags")),
        "the vehicle's effective flags convert to visibility"
    );
    let subtypes = origin::rows(full_turret, "/types/value/0/subTypes/value")?;
    let [first, second] = subtypes else {
        return Err("two equal authored subtype occurrences".into());
    };
    assert_eq!(
        first["value"], second["value"],
        "equal authored subtype text"
    );
    assert_ne!(
        first["sourceUsesRefs"], second["sourceUsesRefs"],
        "each DataForge array slot retains its own physical source"
    );
    Ok(())
}

fn compare_port_markers(full: &Value, full_port: &Value, marker_port: &Value) -> TestResult {
    for path in [
        "/itemGuid",
        "/itemClassName",
        "/visibility",
        "/types/value/0/type",
        "/types/value/0/subTypes/value/0",
        "/types/value/0/subTypes/value/1",
    ] {
        let complete = origin::at(full_port, path)?;
        let reduced = origin::at(marker_port, path)?;
        assert_eq!(reduced["value"], complete["value"], "same value at {path}");
        assert_eq!(reduced["state"], complete["state"], "same state at {path}");
        let marker = origin::at(reduced, "/containsEncryptedSource")?;
        assert_eq!(
            Some(marker),
            complete.get("containsEncryptedSource"),
            "same immediate marker at {path}"
        );
        assert!(
            !origin::uses(full, complete)?.is_empty(),
            "exact inputs at {path}"
        );
        assert!(
            reduced.get("sourceUsesRefs").is_none(),
            "marker-only cell at {path}"
        );
    }
    Ok(())
}

#[test]
fn direct_loadouts_preserve_nested_occurrences() -> TestResult {
    let (_folder, archive) = fixture()?;
    let snapshot = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?
        .read_loadouts(CatalogRecordSelection::All, None)?;
    assert_marker_inventory(&snapshot.source_inventory);
    let alpha = snapshot
        .rows
        .iter()
        .find(|row| row.entity_guid().to_string() == loadouts_support::guid(ALPHA))
        .ok_or("exact root Ship")?;
    assert!(matches!(alpha.entity_kind(), LoadoutOwnerKind::Ship));
    let nested = alpha.port(&[0, 1]).ok_or("nested physical port")?;
    assert_eq!(nested.name().value().map(String::as_str), Some("gun_2"));
    let last = alpha
        .ports()
        .len()
        .checked_sub(1)
        .ok_or("two physical ports with one name")?;
    let (Some(first), Some(second)) = (alpha.port(&[last - 1]), alpha.port(&[last])) else {
        return Err("each original repeated port is accessible".into());
    };
    assert_eq!(
        first.name().value(),
        second.name().value(),
        "two port occurrences share an authored name"
    );
    assert!(
        !std::ptr::eq(first, second),
        "positions select separate occurrences"
    );
    assert!(alpha.port(&[last + 1]).is_none(), "unavailable occurrence");
    assert!(
        !snapshot.dependencies.is_complete(),
        "fixture retains deliberately unreadable resolver inputs"
    );
    Ok(())
}

#[test]
fn owned_loadouts_preserve_all_reached_roles_after_releasing_each_owner() -> TestResult {
    let (_folder, archive) = fixture()?;
    let parsed = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    let parsed = parsed.parsed(None)?;
    let owned = parsed.read_loadouts(CatalogRecordSelection::All, None)?;
    let mut scoped = BTreeMap::new();
    let visited = parsed.visit_loadouts::<Box<dyn std::error::Error>>(
        CatalogRecordSelection::All,
        None,
        |owner| {
            for reached in &owner.dependencies.alignment {
                let key = (reached.record_index, reached.role);
                if let Some(previous) = scoped.insert(key, reached.state) {
                    assert_eq!(previous, reached.state, "stable physical role state");
                }
            }
            Ok(())
        },
    )?;
    assert_eq!(
        visited.row_count,
        owned.rows.len(),
        "both routes emit the same owners"
    );
    assert!(
        !scoped.is_empty(),
        "fixture reaches physical configuration roles"
    );
    let actual: Vec<_> = owned
        .dependencies
        .alignment
        .iter()
        .map(|reached| ((reached.record_index, reached.role), reached.state))
        .collect();
    assert_eq!(
        actual,
        scoped.into_iter().collect::<Vec<_>>(),
        "the owned fleet retains ordered, distinct physical configuration outcomes"
    );
    assert!(
        !owned.dependencies.resolver.failed_entries().is_empty(),
        "broken vehicle operations remain visible"
    );
    assert_marker_inventory(&owned.source_inventory);
    Ok(())
}

#[test]
fn selected_loadouts_preserve_sparse_and_empty_coverage() -> TestResult {
    let (_folder, archive) = fixture()?;
    let entry = DataForgeEntry::read(&archive)?;
    let first = record_index(&entry, ALPHA)?;
    let session = CatalogQuerySession::from_entry(&archive, &entry, NO_LANGUAGES, None)?;
    let selected = session.read_loadouts(CatalogRecordSelection::RecordIndex(first), None)?;
    assert_selected(&selected, first)?;
    let parsed = session.parsed(None)?;
    let empty_item = record_index(&entry, EMPTY_LOADOUT)?;
    for record_index in [empty_item, u32::MAX] {
        let empty =
            parsed.read_loadouts(CatalogRecordSelection::RecordIndex(record_index), None)?;
        assert!(
            empty.rows.is_empty() && empty.dependencies.alignment.is_empty(),
            "no loadout declared for this physical selection"
        );
    }
    let stop = CancelToken::new();
    stop.cancel();
    assert!(
        matches!(
            parsed.read_loadouts(CatalogRecordSelection::All, Some(&stop)),
            Err(CatalogError::Cancelled)
        ),
        "the All-owner materializer observes cancellation"
    );
    assert!(matches!(
        parsed.read_loadouts(CatalogRecordSelection::RecordIndex(first), Some(&stop)),
        Err(CatalogError::Cancelled)
    ));
    Ok(())
}

fn assert_selected(snapshot: &LoadoutSnapshot, index: u32) -> TestResult {
    let [row] = snapshot.rows.as_slice() else {
        return Err("one physical selected Loadout".into());
    };
    assert_eq!(
        row.record_index(),
        index,
        "the requested physical Record is returned"
    );
    assert!(
        snapshot.dependencies.alignment.iter().any(|dependency| {
            dependency.record_index == index && matches!(dependency.role, AlignmentRole::Port)
        }),
        "the actually read original port configuration enters source coverage",
    );
    assert!(
        snapshot.coverage.unreadable_bodies.is_empty(),
        "selected root body is readable"
    );
    assert_marker_inventory(&snapshot.source_inventory);
    Ok(())
}

fn record_index(entry: &DataForgeEntry, guid: u128) -> TestResult<u32> {
    let expected: Guid = loadouts_support::guid(guid).parse()?;
    entry
        .open()?
        .records()
        .find(|record| record.guid() == expected)
        .map(|record| record.index())
        .ok_or_else(|| "one original fixture Record".into())
}

fn fixture() -> TestResult<(tempfile::TempDir, Archive)> {
    let folder = tempfile::tempdir()?;
    let archive = Archive::open_with_key(
        loadouts_fixture::write_archive(folder.path())?,
        Some(p4kx_testkit::test_key()),
    )?;
    Ok((folder, archive))
}

#[path = "catalog_loadout_root_sdk.rs"]
mod root_identity;

#[path = "catalog_loadout_name_origins.rs"]
mod name_origins;

#[path = "catalog_loadout_visit_sdk.rs"]
mod visit;

#[path = "catalog_loadout_vehicle_prefix_sdk.rs"]
mod vehicle_prefix;
