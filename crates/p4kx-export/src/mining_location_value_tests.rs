// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, EvidenceStatus, Language};

#[path = "mining_location_value_fixture.rs"]
mod malformed;

use super::{TestResult, fixture};
use crate::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use crate::mining_locations::{
    HarvestableLocation, HarvestableLocationValue, MiningLocationOptions,
};
use crate::{CatalogError, StarmapTraversalBudget};

#[test]
fn values_preserve_rows_and_locale_without_certifying_missing_routes() -> TestResult {
    let dir = tempfile::tempdir()?;
    let missing = "Data/ObjectContainers/PU/system/t/absent.socpak";
    let archive = fixture::archive_with_external_targets(&dir.path().join("Data.p4k"), &[missing])?;
    let languages = CatalogLanguageSelection::Selected(&[Language::English]);
    let session = CatalogQuerySession::open(&archive, languages, None)?;
    let parsed = session.parsed(None)?;
    let options = MiningLocationOptions::new(Language::English, None);
    let values = parsed.values_only().read_mining_locations(options)?;
    let checked = parsed.read_mining_locations(options)?;
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "explicit opt-in"
    );
    assert_eq!(values.build, checked.build, "the same Build");
    assert_eq!(values.language, checked.language, "requested locale");
    assert!(
        values.language_available,
        "requested translations were read"
    );
    assert_eq!(
        values.issues.unavailable_placement_occurrences, 2,
        "one unverified gap per route"
    );
    assert!(values.issues.placements_interrupted, "no absence proof");
    assert_eq!(
        checked.coverage.verified_missing_placement_occurrences, 2,
        "checked proofs remain local"
    );
    assert!(
        checked.coverage.has_complete_placement_inventory(),
        "the ordinary read still verifies both absences"
    );
    assert_eq!(
        values.harvestable_occurrences.len(),
        3,
        "two routes and a directory-only entry"
    );
    assert_eq!(values.starmap_objects.len(), 1, "selected planet");
    assert!(
        values.game_texts.iter().any(|row| row
            .translations
            .value()
            .is_some_and(|forms| forms.contains_key(Language::English.code()))),
        "the selected language has translated forms"
    );
    check_logical(
        &checked.harvestable_locations,
        &values.harvestable_locations,
    )?;
    super::check_world(&checked, &values)
}

fn check_logical(
    checked: &[HarvestableLocation],
    values: &[HarvestableLocationValue],
) -> TestResult {
    assert!(!checked.is_empty(), "selected logical locations");
    assert_eq!(values.len(), checked.len(), "all logical locations");
    for (row, value) in checked.iter().zip(values) {
        let mut expected = serde_json::to_value(row)?;
        expected["evidence"] = serde_json::Value::from("unassessed");
        assert_eq!(
            serde_json::to_value(value)?,
            expected,
            "detached logical row"
        );
    }
    Ok(())
}

#[test]
fn values_report_locations_under_a_missing_planet() -> TestResult {
    const UNKNOWN: &str = "10000000-0000-4000-8000-000000000099";
    let dir = tempfile::tempdir()?;
    let archive = fixture::archive_with_planet(&dir.path().join("Data.p4k"), &[], UNKNOWN)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let options = MiningLocationOptions::new(Language::English, None);
    let checked = parsed.read_mining_locations(options)?;
    let values = parsed.values_only().read_mining_locations(options)?;
    let losses = checked.coverage.locations_with_unresolved_parent;
    assert!(losses > 0, "the selected container has a dangling parent");
    assert_eq!(
        values.issues.locations_with_unresolved_parent, losses,
        "an unresolved parent differs from an ordinary system root"
    );
    check_logical(
        &checked.harvestable_locations,
        &values.harvestable_locations,
    )
}

#[test]
fn malformed_mining_links_remain_visible_without_field_notes() -> TestResult {
    let dir = tempfile::tempdir()?;
    for field in ["composition", "globalParams"] {
        let archive =
            malformed::malformed_provider(&dir.path().join(format!("{field}.p4k")), field)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let options = MiningLocationOptions::new(Language::English, None);
        let checked = parsed.read_mining_locations(options)?;
        let values = parsed.values_only().read_mining_locations(options)?;
        assert_eq!(checked.coverage.unreadable_provider_links, 1, "{field}");
        assert_eq!(values.issues.unreadable_provider_links, 1, "{field}");
        super::markers::check(
            &checked.harvestable_provider_presets,
            &values.harvestable_provider_presets,
        )?;
    }
    Ok(())
}

#[test]
fn shared_positive_child_quota_uses_the_same_physical_root_in_both_modes() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = malformed::two_systems(&dir.path().join("Data.p4k"))?;
    let first = archive
        .entries()
        .iter()
        .find(|entry| entry.path().ends_with("system.socpak"))
        .ok_or("physical system root")?;
    let expected = if first.path().ends_with("zsystem.socpak") {
        "z"
    } else {
        "a"
    };
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let mut options = MiningLocationOptions::new(Language::English, None);
    options.starmap_budget = StarmapTraversalBudget::new().with_source_children(1);
    for _ in 0..3 {
        let checked = parsed.read_mining_locations(options)?;
        let values = parsed.values_only().read_mining_locations(options)?;
        let [object] = values.starmap_objects.as_slice() else {
            return Err("only one selected planet".into());
        };
        assert_eq!(
            object.entity_name.value().map(String::as_str),
            Some(expected),
            "physical order"
        );
        assert_eq!(
            object.system.value().map(String::as_str),
            Some(expected),
            "selected root"
        );
        assert!(
            checked.coverage.placement_inventory_incomplete,
            "one limited system"
        );
        assert!(
            values.issues.placements_interrupted,
            "limited traversal remains visible"
        );
        super::check_world(&checked, &values)?;
    }
    Ok(())
}

#[test]
fn values_honor_language_and_traversal_limits() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = fixture::archive(&dir.path().join("Data.p4k"))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let mut options = MiningLocationOptions::new(Language::English, None);
    for budget in [
        StarmapTraversalBudget::new().with_source_children(0),
        StarmapTraversalBudget::new().with_placed_children_per_system(0),
    ] {
        options.starmap_budget = budget;
        let values = parsed.values_only().read_mining_locations(options)?;
        let checked = parsed.read_mining_locations(options)?;
        assert!(
            !values.language_available,
            "the locale was outside the session"
        );
        assert!(
            values.issues.placements_interrupted,
            "the budget interrupted placement traversal"
        );
        assert!(
            values.issues.unavailable_placement_occurrences > 0,
            "observed gaps are visible"
        );
        assert_eq!(
            values.harvestable_occurrences.len(),
            checked.harvestable_occurrences.len(),
            "same budget"
        );
    }
    Ok(())
}

#[test]
fn values_reject_cancelled_or_stale_reads() -> TestResult {
    let dir = tempfile::tempdir()?;
    p4kx_testkit::write_build_manifest(dir.path(), "test-main", "5.0.0", "12345", "original")?;
    let archive = fixture::archive(&dir.path().join("Data.p4k"))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let cancel = CancelToken::default();
    cancel.cancel();
    let options = MiningLocationOptions::new(Language::English, Some(&cancel));
    assert!(
        matches!(
            parsed.values_only().read_mining_locations(options),
            Err(CatalogError::Cancelled)
        ),
        "cancelled reads produce no rows"
    );
    p4kx_testkit::write_build_manifest(dir.path(), "test-main", "5.0.0", "12346", "replacement")?;
    let options = MiningLocationOptions::new(Language::English, None);
    assert!(
        matches!(
            parsed.values_only().read_mining_locations(options),
            Err(CatalogError::ArchiveChanged(_))
        ),
        "a stale parsed session cannot publish preview values"
    );
    Ok(())
}
