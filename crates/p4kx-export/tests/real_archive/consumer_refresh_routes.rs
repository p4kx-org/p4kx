// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::Instant;

use p4kx_export::catalog_queries::{
    CatalogRecordSelection, ContractKey, ReputationRows, ReputationSelection,
};
use p4kx_extraction::Language;
use serde::Serialize;

use super::TestResult;

#[path = "consumer_refresh_compact.rs"]
mod compact;
#[path = "consumer_refresh_equipment.rs"]
mod equipment;
#[path = "consumer_language_projections.rs"]
mod language_projections;
#[path = "consumer_refresh_mining.rs"]
mod mining;
#[path = "consumer_refresh_schedule.rs"]
mod schedule;
use super::receipt::{self, Digest, ReadScope, Routes};
use schedule::Schedule;

const ALL: CatalogRecordSelection = CatalogRecordSelection::All;

pub(super) struct ContractAnchor {
    key: ContractKey,
    sha256: String,
}

pub(super) fn collect(
    scope: &ReadScope<'_, '_>,
    output: &mut Digest,
) -> TestResult<ContractAnchor> {
    let schedule = Schedule::configured()?;
    let window = match std::env::var("P4KX_CONSUMER_LOADOUT_WINDOW") {
        Ok(value) => value.parse::<std::num::NonZeroUsize>()?,
        Err(std::env::VarError::NotPresent) => std::num::NonZeroUsize::MIN,
        Err(error) => return Err(error.into()),
    };
    crate::real_archive_verification::print_line(&format!(
        "consumer schedule={schedule:?} requestedWindow={window} rayonWorkers={}",
        rayon::current_num_threads()
    ));
    let mut missions = Routes::default();
    let mut equipment = Routes::default();
    let mut mining = Routes::default();
    let mut read_missions = || -> TestResult<ContractAnchor> {
        let contract = contracts(scope, &mut missions)?;
        mission_locations(scope, &mut missions)?;
        reputation(scope, &mut missions)?;
        Ok(contract)
    };
    let mut read_equipment = || equipment::collect(scope, &mut equipment, schedule, window);
    let mut read_mining = || mining::collect(scope, &mut mining);
    let contract = match schedule {
        Schedule::Serial => {
            let anchor = read_missions()?;
            read_equipment()?;
            read_mining()?;
            anchor
        }
        Schedule::Overlap => {
            let (anchor, ()) = schedule.pair(
                || {
                    let anchor = read_missions()?;
                    read_mining()?;
                    Ok(anchor)
                },
                read_equipment,
            )?;
            anchor
        }
    };
    missions.publish(output)?;
    equipment.publish(output)?;
    mining.publish(output)?;
    Ok(contract)
}

fn contracts(scope: &ReadScope<'_, '_>, output: &mut Routes) -> TestResult<ContractAnchor> {
    let started = Instant::now();
    scope.parsed.with_contract_summaries(
        ALL,
        scope.cancel,
        |snapshot| -> TestResult<ContractAnchor> {
            scope.verify(
                snapshot.build.as_ref(),
                snapshot.availability,
                &snapshot.coverage.selected,
                &snapshot.source_inventory,
            )?;
            require_english(&snapshot.available_languages)?;
            let mut digest = Digest::default();
            let mut first = None;
            let mut shown = 0_usize;
            for row in &snapshot.rows {
                if row.not_for_release == Some(true) || row.work_in_progress == Some(true) {
                    continue;
                }
                digest.frame(row)?;
                shown += 1;
                if first.is_none() {
                    let parent = row
                        .guid
                        .value()
                        .ok_or("the selected Contract lacks a parent identity")?
                        .get();
                    let child = row.sub_contract_guid.value().map(|value| value.get());
                    let mut selected = Digest::default();
                    selected.frame(row)?;
                    first = Some(ContractAnchor {
                        key: ContractKey::new(parent, child),
                        sha256: selected.finish()?,
                    });
                }
            }
            digest.table("locationQueries", &snapshot.location_queries)?;
            digest.table("publicNames", &snapshot.public_names)?;
            digest.table("gameTexts", &snapshot.game_texts)?;
            digest.frame(&(
                snapshot.rows.len(),
                shown,
                snapshot.coverage.selected.incomplete_fields.len(),
                snapshot.coverage.projection_failures.len(),
                snapshot.coverage.dependencies.forward_failures.len(),
            ))?;
            let first = first.ok_or("the installed Contract workload must emit visible rows")?;
            output.record("contracts", shown, digest, started)?;
            Ok(first)
        },
    )?
}

pub(super) fn verify_on_demand(scope: &ReadScope<'_, '_>, anchor: &ContractAnchor) -> TestResult {
    scope
        .parsed
        .with_contract_summary(anchor.key, scope.cancel, |snapshot| -> TestResult {
            scope.verify(
                snapshot.build.as_ref(),
                snapshot.availability,
                &snapshot.coverage.selected,
                &snapshot.source_inventory,
            )?;
            require_english(&snapshot.available_languages)?;
            let [row] = snapshot.rows.as_slice() else {
                return Err("the keyed Contract must produce one canonical row".into());
            };
            let mut reread = Digest::default();
            reread.frame(row)?;
            if reread.finish()? != anchor.sha256 {
                return Err("the on-demand Contract differs from the refresh row".into());
            }
            Ok(())
        })?
}

fn mission_locations(scope: &ReadScope<'_, '_>, output: &mut Routes) -> TestResult {
    let started = Instant::now();
    scope
        .parsed
        .with_mission_location_templates(ALL, scope.cancel, |snapshot| -> TestResult {
            scope.verify(
                snapshot.build.as_ref(),
                snapshot.availability,
                &snapshot.coverage,
                &snapshot.source_inventory,
            )?;
            require_english(&snapshot.available_languages)?;
            let mut digest = Digest::default();
            digest.table("locations", &snapshot.rows)?;
            digest.table("gameTexts", &snapshot.game_texts)?;
            digest.frame(&snapshot.coverage.incomplete_fields.len())?;
            output.record("missionLocations", snapshot.rows.len(), digest, started)
        })?
}

fn reputation(scope: &ReadScope<'_, '_>, output: &mut Routes) -> TestResult {
    let started = Instant::now();
    let mut selection = ReputationSelection::ranks();
    selection.faction_reputations = Some(ALL);
    scope
        .parsed
        .with_reputation(selection, scope.cancel, |snapshot| -> TestResult {
            receipt::verify_markers(&snapshot.source_inventory)?;
            if snapshot.build.as_ref() != Some(scope.build) {
                return Err("the Reputation result differs from the selected Build".into());
            }
            require_english(&snapshot.available_languages)?;
            let mut digest = Digest::default();
            let count = ranks(
                "factions",
                snapshot.faction_reputations.as_ref(),
                &mut digest,
            )? + ranks("scopes", snapshot.scopes.as_ref(), &mut digest)?
                + ranks("standings", snapshot.standings.as_ref(), &mut digest)?;
            digest.table("publicNames", &snapshot.public_names)?;
            digest.table("gameTexts", &snapshot.game_texts)?;
            output.record("reputation", count, digest, started)
        })??;
    reputation_rewards(scope, output)
}

fn ranks<T: Serialize>(
    name: &str,
    rows: Option<&ReputationRows<T>>,
    digest: &mut Digest,
) -> TestResult<usize> {
    let rows = checked_ranks(rows)?;
    digest.table(name, &rows.rows)?;
    digest.frame(&rows.coverage.incomplete_fields.len())?;
    Ok(rows.rows.len())
}

fn checked_ranks<T>(rows: Option<&ReputationRows<T>>) -> TestResult<&ReputationRows<T>> {
    let rows = rows.ok_or("the requested Reputation family is missing")?;
    receipt::verify_coverage(rows.availability, &rows.coverage)?;
    Ok(rows)
}

fn reputation_rewards(scope: &ReadScope<'_, '_>, output: &mut Routes) -> TestResult {
    let started = Instant::now();
    scope
        .parsed
        .with_reputation_reward_amounts(ALL, scope.cancel, |snapshot| -> TestResult {
            scope.verify(
                snapshot.build.as_ref(),
                snapshot.availability,
                &snapshot.coverage,
                &snapshot.source_inventory,
            )?;
            let mut digest = Digest::default();
            digest.table("rewards", &snapshot.rows)?;
            digest.frame(&snapshot.coverage.incomplete_fields.len())?;
            output.record("reputationRewards", snapshot.rows.len(), digest, started)
        })?
}

fn require_english(available: &[Language]) -> TestResult {
    if !available.contains(&Language::English) {
        return Err("the selected English localization was unavailable".into());
    }
    Ok(())
}
