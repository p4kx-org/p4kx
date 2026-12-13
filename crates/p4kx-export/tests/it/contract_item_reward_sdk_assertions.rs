// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{BoardCandidateSnapshot, ContractSummaries};
use serde_json::{Value, json};

use super::{definition, fixture};
use crate::catalog_contracts;
use crate::health_origin_assertions as origin;
use crate::health_origin_fixture::{self, TestResult};

pub(super) fn verify_summary_item_rewards(
    summary: &ContractSummaries<'_>,
    catalog: &Value,
) -> TestResult {
    assert_eq!(
        summary.rows.len(),
        3,
        "the parent and both children are present"
    );
    let rewards = summary
        .item_rewards
        .iter()
        .map(|reward| serde_json::to_value(&reward.result))
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(
        rewards.as_slice(),
        origin::rows(definition(catalog)?, "/itemRewardResults")?,
        "the compact result table retains the catalog reward order"
    );
    for row in &summary.rows {
        let sub = row
            .sub_contract_guid
            .value()
            .map(|guid| guid.get().to_string());
        let expected = catalog_contracts::entry(
            catalog,
            &health_origin_fixture::guid(fixture::PARENT),
            sub.as_deref(),
        )?;
        assert_eq!(
            serde_json::to_value(&row.item_reward_results)?,
            *origin::at(expected, "/itemRewardResults")?,
            "the summary uses the same item rewards as the catalog entry"
        );
        for link in &row.item_reward_results {
            assert_eq!(
                link.origin().contains_encrypted_source(),
                Some(true),
                "the reward link retains the encrypted generator marker"
            );
            let resolved = summary
                .item_reward(row, *link.value().ok_or("present item reward link")?)
                .ok_or("compact item reward")?;
            let entity = resolved.entity_class().value().ok_or("rewarded entity")?;
            assert_eq!(
                entity.guid().value().map(ToString::to_string),
                Some(health_origin_fixture::guid(fixture::ENTITY_ID)),
                "the link resolves the authored entity in the same snapshot"
            );
        }
    }
    Ok(())
}

pub(super) fn verify_board_item_reward(snapshot: &BoardCandidateSnapshot<'_, '_>) -> TestResult {
    let row = snapshot
        .summaries
        .first()
        .ok_or("board candidate summary")?;
    let link = row.item_reward_results.first().ok_or("item reward link")?;
    let reward = snapshot
        .item_reward(row, *link.value().ok_or("present item reward link")?)
        .ok_or("board candidate item reward")?;
    let result = serde_json::to_value(reward)?;
    let snapshot = serde_json::to_value(snapshot)?;
    let record = json!(row.source_record_index);
    assert!(
        origin::rows(&snapshot, "/itemRewards")?
            .iter()
            .any(|entry| {
                entry.get("sourceRecordIndex") == Some(&record)
                    && entry.get("result") == Some(&result)
            }),
        "the board snapshot serializes the selected result under its generator record"
    );
    Ok(())
}
