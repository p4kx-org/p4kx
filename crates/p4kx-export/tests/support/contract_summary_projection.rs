// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_export::catalog_queries::{ContractSnapshot, ContractSummaries};
use serde::Serialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Ordered per-row digests keep the installed comparison independent of payload size.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Projection {
    rows: Vec<[u8; 32]>,
    local_generators: Vec<[u8; 32]>,
    queries: Vec<[u8; 32]>,
    sets: Vec<[u8; 32]>,
}

fn digest(value: &impl Serialize) -> Result<[u8; 32]> {
    let mut value = serde_json::to_value(value)?;
    value.sort_all_objects();
    Ok(Sha256::digest(serde_json::to_vec(&value)?).into())
}

pub(super) fn compact(snapshot: &ContractSummaries<'_>) -> Result<Projection> {
    Ok(Projection {
        rows: snapshot.rows.iter().map(digest).collect::<Result<_>>()?,
        local_generators: snapshot
            .local_generators
            .iter()
            .map(digest)
            .collect::<Result<_>>()?,
        queries: snapshot
            .location_queries
            .iter()
            .map(digest)
            .collect::<Result<_>>()?,
        sets: snapshot
            .location_sets
            .iter()
            .map(digest)
            .collect::<Result<_>>()?,
    })
}

const PROJECTED_BASE_FIELDS: &[&str] = &[
    "fieldOrigins",
    "guid",
    "subContractGuid",
    "debugName",
    "handler",
    "handlerIndex",
    "templatePreShowObjectives",
    "hasCalculatedRewardOnSuccess",
    "handlerNotForRelease",
    "handlerWorkInProgress",
    "faction",
    "templateGuid",
    "missionBoardAvailability",
    "localGeneratorScope",
    "hideInMobiGlas",
    "notForRelease",
    "workInProgress",
    "blueprintRewards",
    "itemRewardResults",
    "fixedRewards",
    "giverFaction",
    "offeredAt",
    "canBeShared",
    "cooldownLayer",
    "cooldownLayers",
    "hasPersonalCooldown",
    "personalCooldownTime",
    "personalCooldownTimeVariation",
    "abandonedCooldownTime",
    "abandonedCooldownTimeVariation",
    "buyInAmount",
    "canReacceptAfterAbandoning",
    "canReacceptAfterFailing",
    "minStandingGuid",
    "maxStandingGuid",
    "standingRequirements",
    "completionSelectionComplete",
    "completionRequirements",
    "haulingOrders",
    "locationPrerequisites",
    "propertySetGuids",
    "locationQueries",
    "reputationGains",
];

pub(super) fn detailed(snapshot: &ContractSnapshot<'_>) -> Result<Projection> {
    if snapshot.rows.len() != snapshot.mission_titles.len() {
        return Err("contract and title row counts differ".into());
    }
    let rows = snapshot
        .rows
        .iter()
        .zip(&snapshot.mission_titles)
        .map(|(row, texts)| {
            let local = snapshot.local_generator(row);
            if local.and_then(|config| config.scope()?.value()).copied()
                != row.base.local_generator_scope
                || local
                    .and_then(|config| config.mission_board_availability()?.value())
                    .copied()
                    != row.base.mission_board_availability
            {
                return Err("detailed row differs from its linked handler configuration".into());
            }
            let mut projected = serde_json::to_value(row)?;
            let fields = projected.as_object_mut().ok_or("detailed contract row")?;
            let mut summary = Map::new();
            summary.insert("sourceHandler".to_owned(), json!(row.base.source.handler()));
            for &field in PROJECTED_BASE_FIELDS {
                let value = fields
                    .remove(field)
                    .ok_or_else(|| format!("the detailed contract must include {field}"))?;
                summary.insert(field.to_owned(), value);
            }
            summary.insert(
                "sourceRecordIndex".to_owned(),
                json!(row.base.source.record_index()),
            );
            summary.insert("title".to_owned(), serde_json::to_value(&texts.title)?);
            summary.insert(
                "description".to_owned(),
                serde_json::to_value(&texts.description)?,
            );
            digest(&summary)
        })
        .collect::<Result<Vec<_>>>()?;
    let sets = linked_sets(snapshot)?;
    Ok(Projection {
        rows,
        local_generators: snapshot
            .local_generators
            .iter()
            .map(digest)
            .collect::<Result<_>>()?,
        queries: snapshot
            .location_queries
            .iter()
            .map(digest)
            .collect::<Result<_>>()?,
        sets,
    })
}

fn linked_sets(snapshot: &ContractSnapshot<'_>) -> Result<Vec<[u8; 32]>> {
    let linked: std::collections::HashSet<_> = snapshot
        .rows
        .iter()
        .flat_map(|row| &row.base.property_set_guids)
        .collect();
    let mut sets = Vec::new();
    for set in &snapshot.mission_property_sets {
        if !linked.contains(&set.guid) {
            continue;
        }
        let mut properties = serde_json::to_value(&set.properties)?;
        for slot in properties
            .as_array_mut()
            .ok_or("slots")?
            .iter_mut()
            .filter_map(Value::as_object_mut)
        {
            let mut value = slot.remove("value").ok_or("property payload")?;
            let options = if value.get("type").and_then(Value::as_str) == Some("stringHash") {
                value
                    .as_object_mut()
                    .ok_or("string options")?
                    .remove("options")
                    .ok_or("options")?
            } else {
                Value::Null
            };
            slot.insert("stringOptions".to_owned(), options);
            let origins = slot
                .get_mut("fieldOrigins")
                .and_then(Value::as_object_mut)
                .ok_or("property origins")?;
            origins.remove("/value/type");
            for (path, origin) in std::mem::take(origins) {
                origins.insert(path.replacen("/value/options", "/stringOptions", 1), origin);
            }
            if value.get("type").and_then(Value::as_str) == Some("scopedLocation") {
                value.as_object_mut().ok_or("location")?.remove("type");
            } else {
                value = Value::Null;
            }
            slot.insert("scopedLocation".to_owned(), value);
        }
        sets.push(digest(&json!({
            "guid": set.guid,
            "recordGuid": set.record_guid,
            "sourceLocation": set.source_location,
            "level": set.level,
            "properties": properties,
        }))?);
    }
    Ok(sets)
}
