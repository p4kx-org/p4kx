// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;

use p4kx_export::Kind;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
    ContractGeneratorDefinition, ContractOccurrence, ContractSnapshot, DatasetAvailability,
    GameTextRef, SourceValueRef,
};
use p4kx_extraction::{Archive, DataForgeEntry, SourcedValue};
use serde_json::{Value, json};

use super::super::super::RowDigest;
use super::super::{
    OrderedRows, RetainedMarkerEvidence, ScopedTextProof, StreamedRowPaths, TestResult,
    fingerprint, wire_row, with_bound_measurement_from_producer,
};
use super::{OwnerScope, Route, TextRows};
use crate::real_archive_catalog_table_parity::{RetainedOriginClosure, require_marker_inventory};
use crate::real_archive_verification::print_line;

#[path = "real_archive_contract_location_parity.rs"]
mod locations;
#[path = "real_archive_contract_markers.rs"]
pub(super) mod markers;
#[path = "real_archive_contract_projection_pools.rs"]
mod pools;
#[path = "real_archive_contract_selection.rs"]
mod selection;
#[path = "real_archive_contract_projection_tests.rs"]
mod tests;

use markers::Markers;
use selection::{Evidence, Selection};

const PATHS: [&str; 2] = ["/projections/contracts", "/projections/missionTitles"];
const PRODUCER: &str = "P4KX_CONTRACT_PROJECTION_CATALOG_PRODUCER_REVISION";

struct Proof {
    markers: BTreeMap<&'static str, Markers>,
    rows: [RowDigest; 2],
    availability: DatasetAvailability,
    texts: ScopedTextProof,
    owners: usize,
    context_owners: [usize; 2],
    shadowed: usize,
    incomplete: usize,
    text_count: usize,
    pools: pools::Pools,
}

#[test]
#[ignore = "same Build: configure the installed Archive and sealed Normal Full producer"]
fn installed_contract_projections_match_one_complete_catalog() -> TestResult {
    compare(None)
}

fn compare(selection: Option<Selection>) -> TestResult {
    let producer = env::var(PRODUCER)?;
    let (report, receipt, markers) = with_bound_measurement_from_producer(
        &producer,
        |archive, measurement| {
            let selected = selection.map(|request| request.read(archive)).transpose()?;
            let receipt = selected.as_ref().map(Evidence::receipt);
            let proof = query(archive, selected)?;
            let pools = proof.pools.finish()?;
            let counts = measurement.verify_retained_marker_scope_with_origins(
                StreamedRowPaths::Tables(PATHS),
                [proof.availability; 2],
                RetainedMarkerEvidence {
                    rows: proof.rows,
                    members: &[],
                    texts: Some(&proof.texts),
                },
                &RetainedOriginClosure::with_inputs(),
                |capture, origins| pools.project(capture, origins),
                |catalog| pools.verify(catalog),
            )?;
            let report = format!(
                "Contract projections match: generators={} [templates,brokers]={:?} contracts={} titles={} shadowed={} incompleteOwners={} projectionGameTexts={} [entities,npcs,ships,locations]={:?} sourceUses={} physicalSources={}",
                proof.owners,
                proof.context_owners,
                counts.rows[0],
                counts.rows[1],
                proof.shadowed,
                proof.incomplete,
                proof.text_count,
                pools.counts(),
                counts.source_uses,
                counts.physical_sources,
            );
            Ok((report, receipt, proof.markers))
        },
    )?;
    print_line(&report);
    if let Some(receipt) = receipt {
        print_line(&receipt);
    } else {
        for (dataset, markers) in markers {
            let claim = json!({"dataset": dataset, "contractMarkers": markers});
            print_line(&format!("contractProjectionMarkerExpected={claim}"));
        }
    }
    Ok(())
}

fn original_scopes(entry: &DataForgeEntry) -> TestResult<[OwnerScope; 3]> {
    let forge = entry.open()?;
    Ok([
        OwnerScope::read(&forge, Kind::Contracts)?,
        OwnerScope::read(&forge, Kind::ContractTemplates)?,
        OwnerScope::read(&forge, Kind::MissionBrokerEntries)?,
    ])
}

fn query(archive: &Archive, selected: Option<Evidence>) -> TestResult<Proof> {
    let entry = DataForgeEntry::read(archive)?;
    let [original, templates, brokers] = original_scopes(&entry)?;
    let session = CatalogQuerySession::from_entry(
        archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?;
    let parsed = session.parsed(None)?;
    let all = CatalogRecordSelection::All;
    let mut proof = parsed.with_contracts(all, None, |snapshot| {
        retain_selection(archive, &original, selected, snapshot)
    })??;
    // Contract queries include reached dependencies. Unlinked Templates and Brokers
    // can contribute additional content to the global arrays.
    parsed.with_contract_template_context(all, None, |snapshot| -> TestResult {
        super::Probe::check_templates(Some(&templates), &snapshot)?;
        proof.context_owners[0] = snapshot.owners.len();
        pools::check_context(
            archive,
            &templates,
            snapshot.build.as_ref(),
            snapshot.availability,
            &snapshot.coverage,
            &snapshot.source_inventory,
        )?;
        let markers = proof.pools.merge(
            &snapshot.entity_spawns,
            &snapshot.npc_spawns,
            &snapshot.ship_spawns,
            &snapshot.location_queries,
            &snapshot.game_texts,
            &mut proof.texts,
        )?;
        proof.markers.insert(Route::Templates.dataset(), markers);
        Ok(())
    })??;
    parsed.with_mission_broker_context(all, None, |snapshot| -> TestResult {
        super::Probe::check_brokers(Some(&brokers), &snapshot)?;
        proof.context_owners[1] = snapshot.owners.len();
        pools::check_context(
            archive,
            &brokers,
            snapshot.build.as_ref(),
            snapshot.availability,
            &snapshot.coverage,
            &snapshot.source_inventory,
        )?;
        let markers = proof.pools.merge(
            &snapshot.entity_spawns,
            &snapshot.npc_spawns,
            &snapshot.ship_spawns,
            &snapshot.location_queries,
            &snapshot.game_texts,
            &mut proof.texts,
        )?;
        proof.markers.insert(Route::Brokers.dataset(), markers);
        Ok(())
    })??;
    Ok(proof)
}

fn retain_selection(
    archive: &Archive,
    scope: &OwnerScope,
    selected: Option<Evidence>,
    snapshot: ContractSnapshot<'_>,
) -> TestResult<Proof> {
    if snapshot.build.as_ref() != archive.build() {
        return Err("the contract query identifies a different Archive Build".into());
    }
    match selected {
        Some(evidence) => evidence.retain(scope, snapshot),
        None => retain(scope, snapshot, ScopedTextProof::default()),
    }
}

fn retain(
    scope: &OwnerScope,
    snapshot: ContractSnapshot<'_>,
    mut texts: ScopedTextProof,
) -> TestResult<Proof> {
    require_marker_inventory(&snapshot.source_inventory)?;
    check_coverage(scope, &snapshot)?;
    check_occurrences(&snapshot)?;
    let owners = snapshot.generators.len();
    let wanted = text_keys(&snapshot);
    let selected =
        TextRows::localized(&snapshot.game_texts, &snapshot.available_languages, wanted)?;
    drop(snapshot.generators);
    let (contracts, contract_markers) = markers::digest(&snapshot.rows)?;
    let (titles, title_markers) = markers::digest(&snapshot.mission_titles)?;
    drop((snapshot.rows, snapshot.mission_titles));
    texts.retain_markers(&[] as &[Value], &selected.protected)?;
    let mut pools = pools::Pools::default();
    let mut markers = pools.merge(
        &snapshot.entity_spawns,
        &snapshot.npc_spawns,
        &snapshot.ship_spawns,
        &snapshot.location_queries,
        &snapshot.game_texts,
        &mut texts,
    )?;
    markers.add_projections([contract_markers, title_markers]);
    Ok(Proof {
        markers: BTreeMap::from([(Route::PropertySets.dataset(), markers)]),
        pools,
        context_owners: [0; 2],
        rows: [contracts, titles],
        availability: snapshot.availability,
        texts,
        owners,
        shadowed: snapshot.coverage.shadowed_candidates.len(),
        incomplete: snapshot.coverage.selected.incomplete_fields.len(),
        text_count: selected.protected.len(),
    })
}

fn check_coverage(scope: &OwnerScope, snapshot: &ContractSnapshot<'_>) -> TestResult {
    let coverage = &snapshot.coverage;
    let selected = &coverage.selected;
    let dependencies = &coverage.dependencies;
    if !matches!(snapshot.availability, DatasetAvailability::Available)
        || snapshot.rows.is_empty()
        || !selected.unreadable_headers.is_empty()
        || !selected.unreadable_bodies.is_empty()
        || selected.skipped_leftovers != scope.skipped
        || !dependencies.unreadable_headers.is_empty()
        || !dependencies.survey_failures.is_empty()
        || !dependencies.forward_failures.is_empty()
        || !coverage.projection_failures.is_empty()
        || !snapshot.dependency_generators.is_empty()
    {
        return Err(
            "the all-owner contract query has incomplete read or projection coverage".into(),
        );
    }
    scope.check_positions(dependencies.surveyed_generators.iter().copied())?;
    scope.check_headers(
        snapshot
            .generators
            .iter()
            .map(ContractGeneratorDefinition::header),
    )
}

#[derive(PartialEq, Eq, Hash)]
struct Site {
    owner: u32,
    handler: u64,
    contract: u64,
    sub_contract: Option<u64>,
}

impl From<&ContractOccurrence> for Site {
    fn from(value: &ContractOccurrence) -> Self {
        Self {
            owner: value.record_index(),
            handler: value.handler().value_index(),
            contract: value.contract().value_index(),
            sub_contract: value.sub_contract().map(SourceValueRef::value_index),
        }
    }
}

fn check_occurrences(snapshot: &ContractSnapshot<'_>) -> TestResult {
    if snapshot.rows.len() != snapshot.mission_titles.len() {
        return Err("the SDK contract and title counts differ".into());
    }
    let mut owners = HashMap::new();
    for owner in &snapshot.generators {
        let index = owner
            .header()
            .record_index()
            .value()
            .ok_or("missing owner index")?;
        owners.insert(*index, owner);
    }
    if snapshot
        .coverage
        .selected
        .incomplete_fields
        .iter()
        .any(|index| !owners.contains_key(index))
        || snapshot
            .coverage
            .shadowed_candidates
            .iter()
            .any(|candidate| {
                candidate.selected_record_index == candidate.winner_record_index
                    || !owners.contains_key(&candidate.selected_record_index)
                    || !owners.contains_key(&candidate.winner_record_index)
            })
    {
        return Err("a contract diagnostic cites an invalid Generator owner".into());
    }
    let mut seen = HashSet::new();
    for (row, title) in snapshot.rows.iter().zip(&snapshot.mission_titles) {
        let source = &row.base.source;
        let site = Site::from(source);
        let owner = owners
            .get(&site.owner)
            .ok_or("contract cites an unknown Generator")?;
        let length = u64::try_from(owner.source().values().len())?;
        if site != Site::from(&title.contract)
            || owner.input_ref() != source.input_ref()
            || owner.input_ref() != title.contract.input_ref()
            || owner.header().guid().value() != Some(&row.base.record_guid.get())
            || site.handler >= length
            || site.contract >= length
            || site.sub_contract.is_some_and(|index| index >= length)
            || !seen.insert(site)
        {
            return Err(
                "contract and title must identify one distinct physical Generator occurrence"
                    .into(),
            );
        }
    }
    Ok(())
}

fn text_keys<'a>(snapshot: &'a ContractSnapshot<'_>) -> HashSet<&'a str> {
    let mut keys = HashSet::new();
    for row in &snapshot.rows {
        let base = &row.base;
        let faction = base
            .faction
            .as_ref()
            .and_then(|value| value.display_name.as_ref());
        let places = base
            .pickup_places
            .iter()
            .filter_map(|place| place.place.as_ref());
        keys.extend(
            std::iter::once(&base.contractor)
                .chain(base.mission_type.as_ref())
                .chain(faction)
                .chain(places)
                .filter_map(SourcedValue::value)
                .map(GameTextRef::as_str),
        );
    }
    for row in &snapshot.mission_titles {
        keys.extend(
            [row.title.key.value(), row.description.key.value()]
                .into_iter()
                .flatten()
                .map(GameTextRef::as_str),
        );
    }
    keys
}
