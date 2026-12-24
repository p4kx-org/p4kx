// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{FieldOrigins, StructValue, Value};

use crate::blueprint::as_struct;
use crate::catalog_read::original::OriginalFlowFields;
use crate::contract_missions::{StandingLevel, StandingRequirement};
use crate::guid_text::CatalogGuid;
use crate::mission_entry_source::origins::{self, Selection};
use crate::mission_giver::FactionLink;
use crate::mission_layers::{items, items_value, one};
use crate::mission_results::link;
use crate::record_fields::{self, boolean};
use crate::{CatalogError, ExportAccountingError};

const REQUIREMENT_FIELDS: [(&str, &str); 6] = [
    ("exclude", "exclude"),
    (
        "includePrerequisiteWhenSharing",
        "includePrerequisiteWhenSharing",
    ),
    ("factionReputationGuid", "factionReputation"),
    ("scopeGuid", "scope"),
    ("minStandingGuid", "minStanding"),
    ("maxStandingGuid", "maxStanding"),
];

pub(crate) fn requirement_names() -> impl Iterator<Item = &'static str> {
    std::iter::once("level").chain(REQUIREMENT_FIELDS.into_iter().map(|(name, _)| name))
}

pub(crate) fn requirement_paths(index: usize) -> impl Iterator<Item = String> {
    requirement_names().map(move |name| format!("/standingRequirements/{index}/{name}"))
}

const REPUTATION: &str = "ContractPrerequisite_Reputation";

/// Shared parent selections for standing bounds and layered requirements.
#[derive(Debug)]
pub(crate) struct Standing {
    pub(crate) min: Option<CatalogGuid>,
    pub(crate) max: Option<CatalogGuid>,
    inherited: Requirements,
}

#[derive(Debug, Clone, Default)]
struct Requirements {
    rows: Vec<StandingRequirement>,
    membership: Selection,
}

impl Standing {
    pub(crate) fn read<'source>(
        fields: &OriginalFlowFields<'_, '_, 'source>,
        handler: &StructValue<'source>,
        contract: &StructValue<'source>,
        origins: &mut FieldOrigins,
    ) -> Result<Self, CatalogError> {
        let mut inherited = Requirements::default();
        let owner = fields
            .owner_of(handler)?
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        if let Some(availability) =
            fields.observe_struct_selection(owner, "defaultAvailability", |input| {
                inherited.membership.retain(input)
            })?
            && let Value::Struct(parent) = availability.value()
        {
            inherited.append(
                fields,
                origins,
                StandingLevel::Handler,
                parent,
                "prerequisites",
            )?;
        }
        inherited.append(
            fields,
            origins,
            StandingLevel::Contract,
            contract,
            "additionalPrerequisites",
        )?;
        Ok(Self {
            min: record_fields::linked(Some(contract), "minStanding"),
            max: record_fields::linked(Some(contract), "maxStanding"),
            inherited,
        })
    }

    pub(crate) fn requirements_of<'source>(
        &self,
        fields: &OriginalFlowFields<'_, '_, 'source>,
        sub: Option<&StructValue<'source>>,
        origins: &mut FieldOrigins,
    ) -> Result<Vec<StandingRequirement>, CatalogError> {
        let mut requirements = self.inherited.clone();
        if let Some(sub) = sub {
            requirements.append(
                fields,
                origins,
                StandingLevel::SubContract,
                sub,
                "additionalPrerequisites",
            )?;
        }
        if fields.collects_evidence() {
            origins::add(
                origins,
                "/standingRequirements",
                requirements.membership.origin(fields.sources()),
            )?;
        }
        Ok(requirements.rows)
    }
}

impl Requirements {
    fn append<'source>(
        &mut self,
        fields: &OriginalFlowFields<'_, '_, 'source>,
        origins: &mut FieldOrigins,
        level: StandingLevel,
        parent: &StructValue<'source>,
        field: &str,
    ) -> Result<(), CatalogError> {
        let owner = fields
            .owner_of(parent)?
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let Some(list) = fields
            .observe_field_selection(owner, field, &mut |input| self.membership.retain(input))?
        else {
            return Ok(());
        };
        for slot in items_value(list.value()) {
            fields.check_cancel()?;
            self.membership.consult(fields.fact(slot)?)?;
            let Value::Struct(row) = slot else { continue };
            if fields.collects_evidence() {
                self.membership.retain(fields.observe_type(row)?)?;
            }
            if row.type_name() != REPUTATION {
                continue;
            }
            if fields.collects_evidence() {
                let prefix = format!("/standingRequirements/{}", self.rows.len());
                origins::add(
                    origins,
                    &format!("{prefix}/level"),
                    self.membership.origin(fields.sources()),
                )?;
                for (key, name) in REQUIREMENT_FIELDS {
                    origins::add(
                        origins,
                        &format!("{prefix}/{key}"),
                        self.membership.scalar(fields, row, name)?,
                    )?;
                }
            }
            self.rows.push(StandingRequirement {
                level,
                exclude: boolean(Some(row), "exclude"),
                include_prerequisite_when_sharing: boolean(
                    Some(row),
                    "includePrerequisiteWhenSharing",
                ),
                faction_reputation_guid: record_fields::linked(Some(row), "factionReputation"),
                scope_guid: record_fields::linked(Some(row), "scope"),
                min_standing_guid: record_fields::linked(Some(row), "minStanding"),
                max_standing_guid: record_fields::linked(Some(row), "maxStanding"),
            });
        }
        Ok(())
    }
}

/// Returns the faction of the first reputation prerequisite that is no exclusion, in the order of
/// [`Standing::requirements_of`]: handler, contract, sub contract.
pub(crate) fn required_faction<'f>(
    handler: &StructValue<'f>,
    contract: &StructValue<'f>,
    sub: Option<&StructValue<'f>>,
) -> Option<FactionLink<'f>> {
    let availability = one(Some(handler), "defaultAvailability");
    [
        (availability, "prerequisites"),
        (Some(contract), "additionalPrerequisites"),
        (sub, "additionalPrerequisites"),
    ]
    .into_iter()
    .flat_map(|(parent, field)| items(parent, field))
    .filter_map(as_struct)
    .filter(|prerequisite| {
        prerequisite.type_name() == REPUTATION
            && boolean(Some(prerequisite), "exclude") != Some(true)
    })
    .find_map(|prerequisite| link(prerequisite, "factionReputation"))
}
