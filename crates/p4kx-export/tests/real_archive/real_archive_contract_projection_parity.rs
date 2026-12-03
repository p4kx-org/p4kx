// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{HashMap, HashSet};
use std::env;

use p4kx_export::Kind;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
    ContractGeneratorDefinition, ContractOccurrence, ContractSnapshot, DatasetAvailability,
    GameTextRef, SourceValueRef,
};
use p4kx_extraction::{Archive, DataForgeEntry, SourcedValue};
use serde::Serialize;
use serde_json::Value;

use super::super::super::RowDigest;
use super::super::{
    OrderedRows, RetainedMarkerEvidence, ScopedTextProof, StreamedRowPaths, TestResult,
    fingerprint, wire_row, with_bound_measurement_from_producer,
};
use super::{OwnerScope, TextRows};
use crate::real_archive_catalog_table_parity::{RetainedOriginClosure, require_marker_inventory};
use crate::real_archive_verification::print_line;

#[path = "real_archive_contract_projection_tests.rs"]
mod tests;

const PATHS: [&str; 2] = ["/projections/contracts", "/projections/missionTitles"];
const PRODUCER: &str = "P4KX_CONTRACT_PROJECTION_CATALOG_PRODUCER_REVISION";

struct Proof {
    rows: [RowDigest; 2],
    availability: DatasetAvailability,
    texts: ScopedTextProof,
    owners: usize,
    shadowed: usize,
    incomplete: usize,
    text_count: usize,
}

#[test]
#[ignore = "same Build: configure the installed Archive and sealed Normal Full producer"]
fn installed_contract_projections_match_one_complete_catalog() -> TestResult {
    let producer = env::var(PRODUCER)?;
    let report = with_bound_measurement_from_producer(&producer, |archive, measurement| {
        let proof = query(archive)?;
        let counts = measurement.verify_retained_marker_scope_with_origins(
            StreamedRowPaths::Tables(PATHS),
            [proof.availability; 2],
            RetainedMarkerEvidence {
                rows: proof.rows,
                members: &[],
                texts: Some(&proof.texts),
            },
            &RetainedOriginClosure::with_inputs(),
            |_, _| {},
            |_| Ok(()),
        )?;
        Ok(format!(
            "Contract projections match: owners={} contracts={} titles={} shadowed={} incompleteOwners={} gameTexts={} sourceUses={} physicalSources={}",
            proof.owners,
            counts.rows[0],
            counts.rows[1],
            proof.shadowed,
            proof.incomplete,
            proof.text_count,
            counts.source_uses,
            counts.physical_sources,
        ))
    })?;
    print_line(&report);
    Ok(())
}

fn query(archive: &Archive) -> TestResult<Proof> {
    let entry = DataForgeEntry::read(archive)?;
    let original = OwnerScope::read(&entry.open()?, Kind::Contracts)?;
    let session = CatalogQuerySession::from_entry(
        archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?;
    session.with_contracts(CatalogRecordSelection::All, None, |snapshot| {
        if snapshot.build.as_ref() != archive.build() {
            return Err("the contract query identifies a different Archive Build".into());
        }
        retain(&original, snapshot)
    })?
}

fn retain(scope: &OwnerScope, snapshot: ContractSnapshot<'_>) -> TestResult<Proof> {
    require_marker_inventory(&snapshot.source_inventory)?;
    check_coverage(scope, &snapshot)?;
    check_occurrences(&snapshot)?;
    let owners = snapshot.generators.len();
    let wanted = text_keys(&snapshot);
    let selected =
        TextRows::localized(&snapshot.game_texts, &snapshot.available_languages, wanted)?;
    drop(snapshot.generators);
    let rows = [digest(&snapshot.rows)?, digest(&snapshot.mission_titles)?];
    drop((snapshot.rows, snapshot.mission_titles));
    let mut texts = ScopedTextProof::default();
    texts.retain_markers(&[] as &[Value], &selected.protected)?;
    Ok(Proof {
        rows,
        availability: snapshot.availability,
        texts,
        owners,
        shadowed: snapshot.coverage.shadowed_candidates.len(),
        incomplete: snapshot.coverage.selected.incomplete_fields.len(),
        text_count: selected.protected.len(),
    })
}

fn digest(rows: &[impl Serialize]) -> TestResult<RowDigest> {
    let mut ordered = OrderedRows::in_wire_order();
    ordered.use_marker_projection()?;
    for row in rows {
        ordered.append_row(fingerprint(wire_row(row)?)?)?;
    }
    Ok(ordered.finish())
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
