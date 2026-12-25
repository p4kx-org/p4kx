// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{SourceUseRole, SourcedValue, StructValue, Value};

use crate::CatalogError;
use crate::catalog_read::original::{OriginalFlowFields, OriginalValuePart};
use crate::contract_missions::StandingLevel;
use crate::mission_layers;

use super::read::{Evidence, Fact, Reader};
use super::{AuthoredIntro, CompletionRequirement, completion};

const COMPLETED_TAGS: &str = "ContractPrerequisite_CompletedContractTags";
const ADDITIONAL: &str = "additionalPrerequisites";

pub(super) const REQUIRED: &str = "requiredCompletedContractTags";

/// Collects positive grant dependencies without constructing output cells during selection.
pub(crate) fn collect_required_tags(
    handler: &StructValue<'_>,
    contract: &StructValue<'_>,
    sub: Option<&StructValue<'_>>,
    target: &mut std::collections::BTreeSet<p4kx_extraction::Guid>,
) {
    let availability = mission_layers::one(Some(handler), "defaultAvailability");
    for (owner, name) in [
        (availability, "prerequisites"),
        (Some(contract), ADDITIONAL),
        (sub, ADDITIONAL),
    ] {
        for member in mission_layers::items(owner, name) {
            let Value::Struct(group) = member else {
                continue;
            };
            if group.type_name() != COMPLETED_TAGS {
                continue;
            }
            let list = mission_layers::one(Some(group), REQUIRED);
            target.extend(
                mission_layers::items(list, "tags")
                    .iter()
                    .filter_map(crate::record_fields::record_reference)
                    .map(|guid| guid.0),
            );
        }
    }
}

/// Completion requirements captured before the cross-Record grant join.
#[derive(Clone, Debug, Default)]
pub(crate) struct Requirements {
    items: Vec<AuthoredIntro>,
    groups: Vec<std::sync::Arc<CompletionRequirement>>,
    selection: Evidence,
    evidence: Evidence,
}

impl Requirements {
    pub(crate) fn shared<'source>(
        fields: &OriginalFlowFields<'_, '_, 'source>,
        handler: &StructValue<'source>,
        contract: &StructValue<'source>,
    ) -> Result<Self, CatalogError> {
        let reader = Reader::new(fields);
        let mut requirements = Self::default();
        let mut inherited = Evidence::default();
        let handler = reader.owner(handler)?;
        let availability =
            completion::wrapper(&reader, handler, "defaultAvailability", &mut inherited)?;
        if let completion::Wrapper::Owner(availability) = availability {
            requirements.layer(
                &reader,
                availability,
                "prerequisites",
                StandingLevel::Handler,
                inherited,
            )?;
        } else {
            requirements.evidence.extend(&inherited)?;
            requirements.selection.extend(&inherited)?;
        }
        requirements.layer(
            &reader,
            reader.owner(contract)?,
            ADDITIONAL,
            StandingLevel::Contract,
            Evidence::default(),
        )?;
        Ok(requirements)
    }

    pub(crate) fn row<'source>(
        &self,
        fields: &OriginalFlowFields<'_, '_, 'source>,
        sub: Option<&StructValue<'source>>,
    ) -> Result<RowRequirements, CatalogError> {
        let reader = Reader::new(fields);
        let mut requirements = self.clone();
        if let Some(sub) = sub {
            requirements.layer(
                &reader,
                reader.owner(sub)?,
                ADDITIONAL,
                StandingLevel::SubContract,
                Evidence::default(),
            )?;
        }
        Ok(RowRequirements {
            intros: requirements
                .evidence
                .bind(reader.sources(), requirements.items),
            complete: requirements
                .selection
                .bind(reader.sources(), requirements.selection.is_complete()),
            groups: requirements
                .selection
                .bind(reader.sources(), requirements.groups),
        })
    }

    fn layer<'fields, 'scope, 'read, 'source>(
        &mut self,
        reader: &Reader<'fields, 'scope, 'read, 'source>,
        owner: Fact<'fields, 'scope, 'read, 'source>,
        name: &str,
        level: StandingLevel,
        mut path: Evidence,
    ) -> Result<(), CatalogError> {
        let field = reader.field(Some(owner), name, &mut path)?;
        if let Some(field) = field {
            check_shape(field.value(), &mut path);
        }
        self.evidence.extend(&path)?;
        self.selection.extend(&path)?;
        let Some(field) = field else { return Ok(()) };
        for (index, member) in mission_layers::items_value(field.value())
            .iter()
            .enumerate()
        {
            let prerequisite = reader.fact(member)?;
            let mut observed = Evidence::default();
            observed.consult(prerequisite)?;
            if !matches!(member, Value::Struct(_) | Value::Null) {
                observed.incomplete();
            }
            if prerequisite.collects_evidence() && matches!(member, Value::Struct(_)) {
                observed.retain(
                    prerequisite
                        .observe(OriginalValuePart::ConcreteType, SourceUseRole::Selector)?,
                )?;
            }
            self.evidence.extend(&observed)?;
            self.selection.extend(&observed)?;
            if !matches!(member, Value::Struct(structure) if structure.type_name() == COMPLETED_TAGS)
            {
                continue;
            }
            observed.extend(&path)?;
            self.groups
                .try_reserve(1)
                .map_err(CatalogError::SourceUseAllocation)?;
            self.groups.push(std::sync::Arc::new(completion::group(
                reader,
                prerequisite,
                &observed,
                index,
                completion::Positive {
                    intros: &mut self.items,
                    evidence: &mut self.evidence,
                    level,
                },
            )?));
        }
        Ok(())
    }
}

const fn check_shape(value: &Value<'_>, evidence: &mut Evidence) {
    if !matches!(value, Value::Struct(_) | Value::Array(_) | Value::Null) {
        evidence.incomplete();
    }
}

pub(crate) struct RowRequirements {
    pub(crate) complete: SourcedValue<bool>,
    pub(crate) intros: SourcedValue<Vec<AuthoredIntro>>,
    pub(crate) groups: SourcedValue<Vec<std::sync::Arc<CompletionRequirement>>>,
}
