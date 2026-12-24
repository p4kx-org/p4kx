// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, CancelToken, DataForgeEntry, Guid, Language, ProvenanceMode, SourcedValue,
};
use serde::Serialize;
use serde_json::Value;

#[path = "mining_location_reader_assertions.rs"]
mod assertions;

#[path = "mining_location_reader_fixture.rs"]
mod fixture;

pub(super) use crate::catalog_queries::equipment::markers;

#[path = "mining_location_value_tests.rs"]
mod values;

use fixture::{PLANET, archive};

use super::read_archive;
use crate::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use crate::catalog_query_session::CatalogQuerySource;
use crate::marker_projection;
use crate::mining_locations::{
    HarvestableOccurrence, HarvestableOccurrenceRoute, MiningGameText, MiningLocationOptions,
    MiningLocationSnapshot, MiningLocationValues, MiningStarmapObject, read_mining_locations,
    read_mining_locations_from,
};
use crate::{CatalogError, StarmapTraversalBudget};

type TestResult = Result<(), Box<dyn std::error::Error>>;

pub(super) fn read_with_full_provenance(
    archive: &Archive,
    options: MiningLocationOptions<'_>,
) -> Result<MiningLocationSnapshot, CatalogError> {
    let languages = CatalogLanguageSelection::Selected(std::slice::from_ref(&options.language));
    let session = CatalogQuerySession::open(archive, languages, options.cancel)?;
    let parsed = session.parsed(options.cancel)?;
    parsed.project(options.cancel, |archive, entry, forge| {
        let source = CatalogQuerySource::full_for_test(entry.entry());
        read_archive(archive, source, forge, options, parsed.languages())
    })
}

#[test]
fn reads_five_linked_tables_and_keeps_selected_locale_evidence() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = archive(&dir.path().join("Data.p4k"))?;
    let options = MiningLocationOptions::new(Language::English, None);
    let result = read_with_full_provenance(&archive, options)?;
    assert_eq!(
        result.mineable_elements.len(),
        1,
        "only the admitted elements"
    );
    assert_eq!(
        result.mineable_compositions.len(),
        1,
        "one linked composition"
    );
    assert_eq!(result.harvestable_provider_presets.len(), 1, "one provider");
    assert_eq!(
        result.starmap_objects.len(),
        1,
        "one admitted Starmap object"
    );
    assert_eq!(
        result.harvestable_locations.len(),
        2,
        "the reached and unreached physical containers both contribute"
    );
    assertions::check_links(&result)?;
    assertions::check_localization(&result)?;
    assertions::check_occurrences(&result)?;
    assert!(
        result.coverage.language_available
            && result.coverage.unreadable_record_bodies == 0
            && result.coverage.unreadable_harvest_containers == 0
            && result.coverage.locations_with_unresolved_parent == 0,
        "every selected synthetic input read successfully"
    );
    check_marker_values(&read_mining_locations(&archive, options)?, &result)
}

fn check_marker_values(sdk: &MiningLocationSnapshot, full: &MiningLocationSnapshot) -> TestResult {
    check_marker_inventory(sdk);
    assert_eq!(
        (sdk.build.as_ref(), sdk.language),
        (full.build.as_ref(), full.language),
        "the SDK selects the same Build and language"
    );
    let mut expected = mining_wire(full)?;
    marker_projection::project_full_value(&mut expected)?;
    assert_eq!(
        mining_wire(sdk)?,
        expected,
        "the public route preserves mining values, typed states, localization and encryption markers"
    );
    Ok(())
}

fn mining_wire(snapshot: &MiningLocationSnapshot) -> Result<Value, serde_json::Error> {
    serde_json::to_value((
        &snapshot.mineable_elements,
        &snapshot.mineable_compositions,
        &snapshot.harvestable_provider_presets,
        &snapshot.harvestable_locations,
        &snapshot.resource_types,
        &snapshot.public_names,
        world_rows(
            &snapshot.harvestable_occurrences,
            &snapshot.starmap_objects,
            &snapshot.game_texts,
        ),
    ))
}

pub(super) fn check_world(
    checked: &MiningLocationSnapshot,
    values: &MiningLocationValues,
) -> TestResult {
    markers::check(
        &[world_rows(
            &checked.harvestable_occurrences,
            &checked.starmap_objects,
            &checked.game_texts,
        )],
        &[world_rows(
            &values.harvestable_occurrences,
            &values.starmap_objects,
            &values.game_texts,
        )],
    )
}

fn world_rows<'a>(
    occurrences: &'a [HarvestableOccurrence],
    objects: &'a [MiningStarmapObject],
    texts: &'a [MiningGameText],
) -> impl Serialize + 'a {
    (
        occurrences
            .iter()
            .map(occurrence_values)
            .collect::<Vec<_>>(),
        objects.iter().map(starmap_values).collect::<Vec<_>>(),
        texts.iter().map(text_values).collect::<Vec<_>>(),
    )
}

fn occurrence_values(row: &HarvestableOccurrence) -> impl Serialize + '_ {
    let reached = match &row.route {
        HarvestableOccurrenceRoute::Reached(route) => Some((
            &route.id,
            &route.parent,
            &route.root,
            guid_values(&route.containing_record_guid),
        )),
        HarvestableOccurrenceRoute::Unreached => None,
    };
    (
        guid_values(&row.preset_guid),
        &row.container,
        &row.container_path,
        &row.system,
        row.starmap_object_guid.as_ref().map(Guid::stored),
        reached,
    )
}

fn starmap_values(row: &MiningStarmapObject) -> impl Serialize + '_ {
    (
        &row.source,
        &row.name,
        &row.type_name,
        &row.system,
        &row.entity_name,
        &row.parent,
        guid_values(&row.placed_under_guid),
        &row.position,
        row.mining_claim,
    )
}

fn text_values(row: &MiningGameText) -> impl Serialize + '_ {
    let translations = row.translations.value().map(|forms| {
        forms
            .iter()
            .map(|(key, values)| (key, &values.source_text, &values.display_text))
            .collect::<Vec<_>>()
    });
    (
        &row.id,
        &row.key,
        row.translations.state(),
        row.translations.origin(),
        translations,
    )
}

fn guid_values(value: &SourcedValue<Guid>) -> impl Serialize + '_ {
    (
        value.state(),
        value.value().map(Guid::stored),
        value.origin(),
    )
}

fn check_marker_inventory(snapshot: &MiningLocationSnapshot) {
    let inventory = &snapshot.source_inventory;
    assert_eq!(
        inventory.provenance_mode(),
        ProvenanceMode::MarkersOnly,
        "the public mining reader uses the marker profile"
    );
    assert_eq!(
        (inventory.source_count(), inventory.use_count()),
        (0, 0),
        "the public mining reader retains no detailed registry"
    );
}

#[test]
fn caller_selected_child_budgets_keep_mining_coverage_incomplete() -> TestResult {
    let dir = tempfile::tempdir()?;
    let archive = archive(&dir.path().join("Data.p4k"))?;
    let mut options = MiningLocationOptions::new(Language::English, None);
    for budget in [
        StarmapTraversalBudget::new().with_source_children(0),
        StarmapTraversalBudget::new().with_placed_children_per_system(0),
    ] {
        options.starmap_budget = budget;
        let result = read_mining_locations(&archive, options)?;
        check_marker_inventory(&result);
        assert!(
            result.coverage.placement_inventory_incomplete,
            "selected quota cannot certify complete placement inventory"
        );
        assert!(
            result.coverage.unavailable_placement_occurrences > 0,
            "coverage reports the actual unvisited occurrence scope"
        );
    }
    Ok(())
}

#[test]
fn proved_absence_counts_each_route_without_blocking_complete_mining_placements() -> TestResult {
    const MISSING: &str = "Data/ObjectContainers/PU/system/t/absent.socpak";
    const UNSUPPORTED: &str = "C:/authoring/unsearchable.socpak";
    let dir = tempfile::tempdir()?;
    for (name, targets, unavailable) in [
        ("proved", [MISSING].as_slice(), 0),
        ("mixed", [MISSING, UNSUPPORTED].as_slice(), 2),
    ] {
        let archive = fixture::archive_with_external_targets(
            &dir.path().join(format!("{name}.p4k")),
            targets,
        )?;
        let options = MiningLocationOptions::new(Language::English, None);
        let full = read_with_full_provenance(&archive, options)?;
        let result = read_mining_locations(&archive, options)?;
        check_marker_values(&result, &full)?;
        assert_eq!(
            result.coverage.verified_missing_placement_occurrences, 2,
            "{name}: one declared absence on each of the two tile routes"
        );
        assert_eq!(
            result.coverage.unavailable_placement_occurrences, unavailable,
            "{name}: unverified targets remain unavailable"
        );
        assert_eq!(
            result.coverage.has_complete_placement_inventory(),
            unavailable == 0,
            "{name}: cache reconciliation requires complete placement coverage"
        );
        assertions::check_occurrences(&full)?;
    }
    Ok(())
}

#[test]
fn rejects_foreign_decoded_input_and_cancellation() -> TestResult {
    let dir = tempfile::tempdir()?;
    let first = archive(&dir.path().join("first.p4k"))?;
    let second = archive(&dir.path().join("second.p4k"))?;
    let first_entry = DataForgeEntry::read(&first)?;
    assert!(
        matches!(
            read_mining_locations_from(
                &second,
                &first_entry,
                MiningLocationOptions::new(Language::English, None),
            ),
            Err(CatalogError::SourceOriginMismatch)
        ),
        "matching bytes in another physical Archive cannot lend their provenance"
    );
    let cancel = CancelToken::default();
    cancel.cancel();
    assert!(
        matches!(
            read_mining_locations(
                &first,
                MiningLocationOptions::new(Language::English, Some(&cancel)),
            ),
            Err(CatalogError::Cancelled)
        ),
        "a cancelled refresh publishes no snapshot"
    );
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn reads_installed_mining_locations_without_catalog_publication() -> TestResult {
    use std::io::{self, Write};
    use std::time::Instant;

    use p4kx_testkit::{real_archive_key, real_archive_path};

    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let started = Instant::now();
    let snapshot = read_mining_locations(
        &archive,
        MiningLocationOptions::new(Language::English, None),
    )?;
    check_marker_inventory(&snapshot);
    let counts = [
        snapshot.mineable_elements.len(),
        snapshot.mineable_compositions.len(),
        snapshot.harvestable_provider_presets.len(),
        snapshot.harvestable_locations.len(),
        snapshot.starmap_objects.len(),
    ];
    assert!(
        counts.iter().all(|&count| count > 0),
        "the installed Archive supplies all five tables"
    );
    assert!(
        snapshot.coverage.language_available,
        "the selected locale was loaded"
    );
    assert!(
        !snapshot.harvestable_occurrences.is_empty(),
        "the selected routes are present"
    );
    let build = snapshot.build.as_ref().ok_or("installed Build identity")?;
    writeln!(
        io::stdout(),
        "Mining projection change={} read_ms={} table_counts={counts:?} occurrences={} uses={} unreadable_socs={}",
        build.change_number(),
        started.elapsed().as_millis(),
        snapshot.harvestable_occurrences.len(),
        snapshot.source_inventory.use_count(),
        snapshot.coverage.unreadable_harvest_containers,
    )?;
    Ok(())
}
