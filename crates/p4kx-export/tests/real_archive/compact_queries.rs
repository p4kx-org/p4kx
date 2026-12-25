// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::time::Instant;

use p4kx_export::catalog_queries::contract_locations::ContractLocationBatch;
use p4kx_export::catalog_queries::{CatalogGuid, ReputationSelection};

use super::super as routes;
use super::table::Kind;
use super::{ALL, Group, ReadScope, Run, TestResult, mining, receipt};

fn contract_summaries(
    scope: &ReadScope<'_, '_>,
    run: &Run<'_>,
    group: &mut Group,
) -> TestResult<HashSet<CatalogGuid>> {
    let mut ids = HashSet::new();
    let mut summaries = run.route(Kind::Summaries)?;
    let count = scope.parsed.with_contract_summaries(
        ALL,
        scope.cancel,
        |snapshot| -> TestResult<_> {
            summaries.callback(
                || {
                    scope.verify(
                        snapshot.build.as_ref(),
                        snapshot.availability,
                        &snapshot.coverage.selected,
                        &snapshot.source_inventory,
                    )?;
                    routes::require_english(&snapshot.available_languages)?;
                    ids.extend(snapshot.location_queries.iter().map(|row| row.guid));
                    Ok(())
                },
                |digest| super::snapshot_frame(digest, &snapshot),
                |writer| {
                    writer.row(&(
                        &snapshot.rows,
                        &snapshot.location_queries,
                        &snapshot.public_names,
                        &snapshot.game_texts,
                    ))
                },
            )?;
            Ok(snapshot.rows.len())
        },
    )??;
    summaries.finish(group, count, |_| Ok(()))?;
    Ok(ids)
}

pub(super) fn contracts(scope: &ReadScope<'_, '_>, run: &Run<'_>) -> TestResult<Group> {
    let mut group = Group::default();
    let mut ids = contract_summaries(scope, run, &mut group)?;
    let mut locations = run.route(Kind::LocationUnion)?;
    let summary = scope.parsed.visit_contract_location_queries(
        ContractLocationBatch::CatalogTemplates,
        scope.cancel,
        |snapshot| {
            locations.callback(
                || {
                    scope.verify(
                        snapshot.build.as_ref(),
                        snapshot.availability,
                        &snapshot.coverage,
                        &snapshot.source_inventory,
                    )?;
                    if !snapshot.failures.is_empty()
                        || !snapshot.coverage.incomplete_fields.is_empty()
                    {
                        return Err("incomplete template location query".into());
                    }
                    ids.extend(snapshot.rows.iter().map(|row| row.guid));
                    Ok(())
                },
                |digest| super::snapshot_frame(digest, snapshot),
                |writer| {
                    writer.row(&(
                        snapshot.record_index,
                        &snapshot.owner_guid,
                        &snapshot.rows,
                        snapshot.occurrences.len(),
                    ))?;
                    for occurrence in &snapshot.occurrences {
                        writer.row(&(occurrence.value_ordinal, &occurrence.query_guid))?;
                    }
                    Ok(())
                },
            )
        },
    )?;
    locations.finish(&mut group, ids.len(), |digest| {
        super::snapshot_frame(digest, &summary)
    })?;
    Ok(group)
}

fn mission_locations(scope: &ReadScope<'_, '_>, run: &Run<'_>, group: &mut Group) -> TestResult {
    let mut locations = run.route(Kind::MissionLocations)?;
    let count = scope.parsed.with_mission_location_templates(
        ALL,
        scope.cancel,
        |snapshot| -> TestResult<_> {
            locations.callback(
                || {
                    scope.verify(
                        snapshot.build.as_ref(),
                        snapshot.availability,
                        &snapshot.coverage,
                        &snapshot.source_inventory,
                    )?;
                    routes::require_english(&snapshot.available_languages)
                },
                |digest| super::snapshot_frame(digest, &snapshot),
                |writer| writer.row(&(&snapshot.rows, &snapshot.game_texts)),
            )?;
            Ok(snapshot.rows.len())
        },
    )??;
    locations.finish(group, count, |_| Ok(()))
}

fn reputation(scope: &ReadScope<'_, '_>, run: &Run<'_>, group: &mut Group) -> TestResult {
    let mut ranks = run.route(Kind::Ranks)?;
    let count = scope.parsed.with_reputation(
        ReputationSelection::ranks(),
        scope.cancel,
        |snapshot| -> TestResult<_> {
            let mut rows = 0;
            ranks.callback(
                || {
                    receipt::verify_markers(&snapshot.source_inventory)?;
                    if snapshot.build.as_ref() != Some(scope.build) {
                        return Err("the Reputation result differs from the selected Build".into());
                    }
                    routes::require_english(&snapshot.available_languages)?;
                    rows = routes::checked_ranks(snapshot.scopes.as_ref())?.rows.len()
                        + routes::checked_ranks(snapshot.standings.as_ref())?
                            .rows
                            .len();
                    Ok(())
                },
                |digest| super::snapshot_frame(digest, &snapshot),
                |writer| {
                    writer.row(&(
                        snapshot.scopes.as_ref().map(|rank| &rank.rows),
                        snapshot.standings.as_ref().map(|rank| &rank.rows),
                        &snapshot.public_names,
                        &snapshot.game_texts,
                    ))
                },
            )?;
            Ok(rows)
        },
    )??;
    ranks.finish(group, count, |_| Ok(()))
}

pub(super) fn extras(scope: &ReadScope<'_, '_>, run: &Run<'_>, rebuild: bool) -> TestResult<Group> {
    let mut group = Group::default();
    mission_locations(scope, run, &mut group)?;
    reputation(scope, run, &mut group)?;
    if rebuild {
        let mut locations = run.route(Kind::MiningLocations)?;
        let snapshot = mining::query(scope)?;
        locations.callback(
            || mining::validate(scope, &snapshot),
            |digest| super::snapshot_frame(digest, &snapshot),
            |writer| {
                writer.row(&(
                    &snapshot.mineable_elements,
                    &snapshot.mineable_compositions,
                    &snapshot.harvestable_provider_presets,
                    &snapshot.harvestable_locations,
                    &snapshot.resource_types,
                    &snapshot.public_names,
                ))
            },
        )?;
        locations.finish(&mut group, snapshot.harvestable_locations.len(), |_| Ok(()))?;
    } else if let Some(seed) = run.seed {
        let start = Instant::now();
        let table = seed.previous.mining(&seed.store, run.root)?;
        run.timeline
            .record("miningLocations", "cacheCopyAndValidate", start)?;
        run.stage(&mut group, table)?;
    }
    Ok(group)
}
