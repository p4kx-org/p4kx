// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::Instant;

use p4kx_export::mining_locations::{
    HarvestableOccurrenceRoute, MiningLocationOptions, MiningLocationSnapshot,
};
use p4kx_extraction::{Guid, Language};

use super::super::TestResult;

use super::super::receipt::{self, Digest, ReadScope, Routes};

pub(super) fn collect(scope: &ReadScope<'_, '_>, output: &mut Routes) -> TestResult {
    let started = Instant::now();
    let snapshot = query(scope)?;
    validate(scope, &snapshot)?;
    record(&snapshot, output, started)
}

pub(super) fn query(scope: &ReadScope<'_, '_>) -> TestResult<MiningLocationSnapshot> {
    let snapshot = scope
        .parsed
        .read_mining_locations(MiningLocationOptions::new(Language::English, scope.cancel))?;
    Ok(snapshot)
}

pub(super) fn validate(scope: &ReadScope<'_, '_>, snapshot: &MiningLocationSnapshot) -> TestResult {
    if snapshot.build.as_ref() != Some(scope.build)
        || !snapshot.coverage.language_available
        || !snapshot.coverage.has_complete_placement_inventory()
        || snapshot.coverage.unreadable_record_headers != 0
        || snapshot.coverage.unreadable_record_bodies != 0
        || snapshot.coverage.unreadable_harvest_containers != 0
        || snapshot.harvestable_locations.is_empty()
    {
        return Err("the Mining Location workload lacks readable source coverage".into());
    }
    receipt::verify_markers(&snapshot.source_inventory)
}

fn record(snapshot: &MiningLocationSnapshot, output: &mut Routes, started: Instant) -> TestResult {
    let mut digest = Digest::default();
    digest.table("elements", &snapshot.mineable_elements)?;
    digest.table("compositions", &snapshot.mineable_compositions)?;
    digest.table("providers", &snapshot.harvestable_provider_presets)?;
    digest.table("locations", &snapshot.harvestable_locations)?;
    digest.table("resources", &snapshot.resource_types)?;
    digest.table("publicNames", &snapshot.public_names)?;
    observed_rows(snapshot, &mut digest)?;
    output.record(
        "miningLocations",
        snapshot.harvestable_locations.len(),
        digest,
        started,
    )
}

fn observed_rows(snapshot: &MiningLocationSnapshot, digest: &mut Digest) -> TestResult {
    digest.frame(&("starmapObjects", snapshot.starmap_objects.len()))?;
    for row in &snapshot.starmap_objects {
        digest.frame(&(
            &row.source,
            &row.name,
            &row.type_name,
            &row.system,
            &row.entity_name,
            &row.parent,
            row.placed_under_guid.map_ref(Guid::stored),
            &row.position,
            row.mining_claim,
        ))?;
    }
    digest.frame(&("gameTexts", snapshot.game_texts.len()))?;
    for row in &snapshot.game_texts {
        digest.frame(&(
            &row.id,
            &row.key,
            row.translations.state(),
            row.translations.origin(),
        ))?;
        if let Some(translations) = row.translations.value() {
            for (locale, forms) in translations {
                digest.frame(&(locale, &forms.source_text, &forms.display_text))?;
            }
        }
    }
    occurrence_rows(snapshot, digest)?;
    digest.frame(&(
        snapshot.coverage.verified_missing_placement_occurrences,
        snapshot.coverage.unresolved_resource_links,
        snapshot.coverage.unreadable_provider_links,
    ))
}

fn occurrence_rows(snapshot: &MiningLocationSnapshot, digest: &mut Digest) -> TestResult {
    digest.frame(&(
        "harvestableOccurrences",
        snapshot.harvestable_occurrences.len(),
    ))?;
    for row in &snapshot.harvestable_occurrences {
        digest.frame(&(
            row.preset_guid.map_ref(Guid::stored),
            &row.container,
            &row.container_path,
            &row.system,
            row.starmap_object_guid.as_ref().map(Guid::stored),
        ))?;
        match &row.route {
            HarvestableOccurrenceRoute::Reached(route) => digest.frame(&(
                "reached",
                &route.root,
                &route.id,
                &route.parent,
                route.containing_record_guid.map_ref(Guid::stored),
            ))?,
            HarvestableOccurrenceRoute::Unreached => digest.frame(&"unreached")?,
            _ => return Err("the consumer observed an unknown Harvest occurrence route".into()),
        }
    }
    Ok(())
}
