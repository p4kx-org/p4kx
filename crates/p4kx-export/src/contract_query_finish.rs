// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, BTreeSet};

use p4kx_extraction::CancelToken;

use super::read::{Projected, Retention, Transaction};
use super::{
    ContractKey, ContractQueryCoverage, ContractQueryDiagnostic, ContractSummary, ShadowedContract,
};
use crate::catalog_projection::CatalogProjection;
use crate::catalog_query_session;
use crate::contract_missions::ContractWithTitles;
use crate::mission_generator::item_reward_results::ContractSummaryItemReward;
use crate::mission_intros::PendingContract;
use crate::{CatalogError, Kind};

fn finalize<'source>(
    roots: &BTreeSet<u32>,
    target: Option<ContractKey>,
    transaction: &mut Transaction<'source>,
    coverage: &mut ContractQueryCoverage<'source>,
) -> Result<crate::missions::FinalizedContracts<'source>, CatalogError> {
    let mut candidates = BTreeMap::new();
    for row in &transaction.pending {
        if roots.contains(&row.base.source.record_index()) && selected_key(row, target) {
            let key = (
                row.base.guid.value().map(|value| value.0),
                row.base.sub_contract_guid.value().map(|value| value.0),
            );
            candidates
                .entry(key)
                .or_insert_with(Vec::new)
                .push(row.base.source.record_index());
        }
    }
    let finished = crate::missions::finalize_contracts_scoped(
        std::mem::take(&mut transaction.pending),
        &transaction.sets,
        transaction.grants.take(),
        &mut transaction.ledger,
        |row| {
            let owner = row.base.source.record_index();
            let key = (
                row.base.guid.value().map(|value| value.0),
                row.base.sub_contract_guid.value().map(|value| value.0),
            );
            if let (Some(guid), Some(selected)) = (key.0, candidates.get(&key)) {
                for &selected in selected.iter().filter(|&&selected| selected != owner) {
                    coverage.shadowed_candidates.push(ShadowedContract {
                        contract_guid: guid,
                        sub_contract_guid: key.1,
                        selected_record_index: selected,
                        winner_record_index: owner,
                    });
                }
            }
            roots.contains(&owner) && selected_key(row, target)
        },
    )?;
    Ok(finished)
}

pub(super) fn finish<'source>(
    projection: &CatalogProjection<'_, 'source>,
    roots: &BTreeSet<u32>,
    target: Option<ContractKey>,
    mut transaction: Transaction<'source>,
    output: &mut Projected<'source>,
    coverage: &mut ContractQueryCoverage<'source>,
    cancel: Option<&CancelToken>,
) -> Result<(), CatalogError> {
    let mut finished = finalize(roots, target, &mut transaction, coverage)?;
    retain_linked_generators(&finished, output);
    match transaction.retention {
        Retention::Details => {
            for ContractWithTitles { row, titles } in finished.rows {
                output.rows.push(row);
                output.titles.push(titles);
            }
            publish_details(projection, roots, target, &mut transaction, output, cancel)?;
        }
        Retention::Summaries | Retention::SummariesWithShipSpawns => {
            if matches!(transaction.retention, Retention::SummariesWithShipSpawns) {
                retain_ship_encounters(&mut finished.rows, &mut transaction, output, cancel)?;
            }
            output.summaries = finished
                .rows
                .into_iter()
                .map(ContractSummary::from_row)
                .collect();
            retain_linked_item_rewards(output)?;
            let linked = output
                .summaries
                .iter()
                .flat_map(|row| row.property_set_guids.iter().map(|guid| guid.0))
                .collect();
            transaction.sets.retain_guids(&linked);
            let texts = projection.for_kind(Kind::MissionPropertySets);
            for mut set in transaction.sets.into_rows() {
                if cancel.is_some_and(CancelToken::is_cancelled) {
                    return Err(CatalogError::Cancelled);
                }
                for slot in set.properties.iter_mut().flatten() {
                    if let Some(
                        value @ crate::template_property::PropertyValue::StringHash { .. },
                    ) = &mut slot.value
                    {
                        value.publish_texts(&texts, cancel)?;
                    }
                }
                output.location_sets.push(set.into());
            }
            output.locations = transaction.pools.locations.into_values().collect();
        }
    }
    coverage.diagnostics.extend(
        transaction
            .ledger
            .field_diagnostics
            .into_iter()
            .map(ContractQueryDiagnostic::new),
    );
    Ok(())
}

fn retain_ship_encounters(
    rows: &mut [ContractWithTitles<'_>],
    transaction: &mut Transaction<'_>,
    output: &mut Projected<'_>,
    cancel: Option<&CancelToken>,
) -> Result<(), CatalogError> {
    let mut linked = BTreeSet::new();
    output.ship_links.reserve(rows.len());
    for entry in rows {
        catalog_query_session::checkpoint(cancel)?;
        let links = std::mem::take(&mut entry.row.base.ship_spawns);
        linked.extend(links.iter().map(|link| link.pool_guid.text()));
        output.ship_links.push(links);
    }
    for (guid, pool) in std::mem::take(&mut transaction.pools.ships) {
        catalog_query_session::checkpoint(cancel)?;
        if linked.contains(&guid) {
            output.ships.push(pool);
        }
    }
    Ok(())
}

fn retain_linked_item_rewards(output: &mut Projected<'_>) -> Result<(), CatalogError> {
    let mut linked: BTreeSet<_> = output
        .summaries
        .iter()
        .flat_map(|row| {
            row.item_reward_results
                .iter()
                .filter_map(|link| Some((row.source_record_index, link.value()?.value_index())))
        })
        .collect();
    output
        .item_rewards
        .retain(|reward| linked.remove(&reward.key()));
    if !linked.is_empty() {
        return Err(crate::ExportAccountingError::ConflictingSourceDatum.into());
    }
    output
        .item_rewards
        .sort_unstable_by_key(ContractSummaryItemReward::key);
    Ok(())
}

fn publish_details<'source>(
    projection: &CatalogProjection<'_, 'source>,
    roots: &BTreeSet<u32>,
    target: Option<ContractKey>,
    transaction: &mut Transaction<'source>,
    output: &mut Projected<'source>,
    cancel: Option<&CancelToken>,
) -> Result<(), CatalogError> {
    if target.is_some() {
        let linked = output
            .rows
            .iter()
            .flat_map(|row| row.base.property_set_guids.iter())
            .map(|guid| guid.0)
            .collect();
        transaction.sets.retain_guids(&linked);
    } else {
        transaction.sets.retain_owners(roots);
    }
    output.property_sets = std::mem::take(&mut transaction.sets)
        .publish(&projection.for_kind(Kind::MissionPropertySets), cancel)?;
    let pools = std::mem::take(&mut transaction.pools).publish(projection, cancel)?;
    output.ships = pools.ships;
    output.npcs = pools.npcs;
    output.entities = pools.entities;
    output.locations = pools.locations;
    Ok(())
}

fn selected_key(row: &PendingContract<'_>, target: Option<ContractKey>) -> bool {
    target.is_none_or(|target| {
        row.base.guid.value().map(|value| value.0) == Some(target.contract_guid())
            && row.base.sub_contract_guid.value().map(|value| value.0) == target.sub_contract_guid()
    })
}

fn retain_linked_generators(
    finished: &crate::missions::FinalizedContracts<'_>,
    output: &mut Projected<'_>,
) {
    if !output.local_generators.is_empty() {
        let linked: BTreeSet<_> = finished
            .rows
            .iter()
            .map(|entry| {
                (
                    entry.row.base.source.record_index(),
                    entry.row.base.handler_index,
                )
            })
            .collect();
        output
            .local_generators
            .retain(|row| linked.contains(&(row.record_index(), row.handler_index())));
        output
            .local_generators
            .sort_unstable_by_key(|row| (row.record_index(), row.handler_index()));
    }
}
