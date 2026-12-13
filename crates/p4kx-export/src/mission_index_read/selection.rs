// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{DataForgeError, Record};

use crate::Kind;
use crate::catalog_v3::reputation_reward_amount_definition;
use crate::selection::is_mission_reward_path;

const TEMPLATES: &str = "libs/foundry/records/contracts/contracttemplates/";
const TYPES: &str = "libs/foundry/records/missiontype/";
const ORGANIZATIONS: &str = "libs/foundry/records/missiondata/pu_organizations/";
const BROKERS: &str = "libs/foundry/records/missionbroker/";
const FACTIONS: &str = "libs/foundry/records/factions/factionreputation/";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Action {
    Template,
    Type,
    Organization,
    Item,
    Reward,
    Locality,
    Broker,
    Faction,
}

impl Action {
    pub(super) const fn kinds(self) -> &'static [Kind] {
        match self {
            Self::Template => &[
                Kind::Contracts,
                Kind::ContractShipSpawns,
                Kind::ContractLocationQueries,
                Kind::ContractNpcSpawns,
                Kind::ContractEntitySpawns,
            ],
            _ => &[Kind::Contracts],
        }
    }
}

pub(super) fn choose(record: &Record<'_>) -> Result<Option<Action>, DataForgeError> {
    choose_at_path(record, record.record_path()?)
}

pub(crate) enum SelectionError {
    Path(DataForgeError),
    SourceType(DataForgeError, Option<Action>),
}

pub(crate) fn choose_dependency(record: &Record<'_>) -> Option<Result<Action, SelectionError>> {
    match record.record_path() {
        Ok(path) => choose_at_path(record, path)
            .map_err(|error| SelectionError::SourceType(error, path_action(path)))
            .transpose(),
        Err(error) => Some(Err(SelectionError::Path(error))),
    }
}

fn choose_at_path(record: &Record<'_>, path: &str) -> Result<Option<Action>, DataForgeError> {
    if is_mission_reward_path(path) {
        return Ok(Some(Action::Reward));
    }
    let source_type = record.type_name()?;
    if source_type == reputation_reward_amount_definition::SOURCE_TYPE {
        return Ok(Some(Action::Reward));
    }
    let localities = Kind::MissionLocalities.records();
    if localities.matches_path(path) {
        return Ok((source_type == localities.type_name).then_some(Action::Locality));
    }
    if let Some(action) = path_action(path) {
        return Ok(Some(action));
    }
    Ok(match source_type {
        "ContractTemplate" => Some(Action::Template),
        "MissionItem" => Some(Action::Item),
        _ => None,
    })
}

fn path_action(path: &str) -> Option<Action> {
    [
        (TEMPLATES, Action::Template),
        (TYPES, Action::Type),
        (ORGANIZATIONS, Action::Organization),
        (BROKERS, Action::Broker),
        (FACTIONS, Action::Faction),
    ]
    .into_iter()
    .find_map(|(prefix, action)| {
        path.get(..prefix.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
            .then_some(action)
    })
}
