// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Relative field markers shared by contract rows and compact summaries.

use p4kx_extraction::{
    FieldOrigin, FieldOrigins, FieldPath, SourceUse, SourceUseRole, SourceUses, StructValue, Value,
};

use super::MissionEntrySource;
use crate::catalog_read::original::{OriginalFlowFields, OriginalValueFact, OriginalValuePart};
use crate::catalog_v3::mission_sources::local_contract_generator_configuration::{
    AVAILABILITY, BOARD_AVAILABILITY, LOCAL_PARAMS,
};
use crate::{CatalogError, ExportAccountingError};

pub(crate) fn add(
    origins: &mut FieldOrigins,
    path: &str,
    origin: FieldOrigin,
) -> Result<(), CatalogError> {
    let path = FieldPath::parse(path).map_err(CatalogError::field_path)?;
    origins
        .insert(path, origin)
        .map_err(|_| ExportAccountingError::ConflictingSourceDatum.into())
}

pub(crate) const IDENTITY_AND_STANDING: &[&str] = &[
    "/handler",
    "/handlerNotForRelease",
    "/handlerWorkInProgress",
    "/debugName",
    "/notForRelease",
    "/workInProgress",
    "/templateGuid",
    "/minStandingGuid",
    "/maxStandingGuid",
    "/standingRequirements",
];

pub(crate) fn require_fields(schema: &mut schemars::Schema) {
    let required = IDENTITY_AND_STANDING.iter().copied().chain([
        "/handlerIndex",
        "/templatePreShowObjectives",
        "/missionBoardAvailability",
        "/localGeneratorScope",
        "/hasCalculatedRewardOnSuccess",
    ]);
    schema.insert(
        "required".to_owned(),
        required.map(serde_json::Value::from).collect(),
    );
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Selection {
    uses: Vec<SourceUse>,
    incomplete: bool,
}

impl Selection {
    pub(crate) fn retain(&mut self, input: SourceUse) -> Result<(), CatalogError> {
        if input.role() == SourceUseRole::Attempted {
            self.incomplete = true;
        } else {
            self.uses
                .try_reserve(1)
                .map_err(CatalogError::SourceUseAllocation)?;
            self.uses.push(input);
        }
        Ok(())
    }

    pub(crate) fn origin(&self, sources: &SourceUses) -> FieldOrigin {
        sources.origin(&self.uses, !self.incomplete)
    }

    pub(crate) fn consult(
        &mut self,
        fact: &OriginalValueFact<'_, '_, '_>,
    ) -> Result<(), CatalogError> {
        fact.observe_selection(|used| self.retain(used))
    }

    pub(crate) fn scalar<'source>(
        &self,
        fields: &OriginalFlowFields<'_, '_, 'source>,
        owner: &StructValue<'source>,
        name: &str,
    ) -> Result<FieldOrigin, CatalogError> {
        let mut path = self.clone();
        let parent = fields
            .owner_of(owner)?
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        if let Some(fact) =
            fields.observe_field_declaration(parent, name, &mut |input| path.retain(input))?
        {
            if matches!(fact.value(), Value::Null | Value::Error(_)) {
                path.consult(fact)?;
            } else {
                path.retain(fact.observe(OriginalValuePart::Value, SourceUseRole::Payload)?)?;
            }
        }
        Ok(path.origin(fields.sources()))
    }
}

pub(crate) fn handler_index<'source>(
    fields: &OriginalFlowFields<'_, '_, 'source>,
    handler: &StructValue<'source>,
) -> Result<FieldOrigin, CatalogError> {
    let (_, array) = fields
        .field(None, "generators")?
        .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
    let slot = fields
        .owner_of(handler)?
        .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
    if !fields.collects_evidence() {
        return Ok(fields.sources().origin(&[], false));
    }
    Ok(fields.sources().origin(
        &[
            array.observe(OriginalValuePart::FieldName, SourceUseRole::Selector)?,
            array.observe(OriginalValuePart::Value, SourceUseRole::Selector)?,
            slot.observe(OriginalValuePart::ConcreteType, SourceUseRole::Conversion)?,
        ],
        true,
    ))
}

fn absent_board<'source>(
    fields: &OriginalFlowFields<'_, '_, 'source>,
    handler: &StructValue<'source>,
) -> Result<FieldOrigin, CatalogError> {
    let owner = fields
        .owner_of(handler)?
        .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
    let mut path = Selection::default();
    if let Some(parent) =
        fields.observe_field_selection(owner, AVAILABILITY, &mut |input| path.retain(input))?
        && matches!(parent.value(), Value::Struct(_))
    {
        fields.observe_field_declaration(parent, BOARD_AVAILABILITY, &mut |input| {
            path.retain(input)
        })?;
    }
    Ok(path.origin(fields.sources()))
}

impl<'source> MissionEntrySource<'_, 'source> {
    pub(super) fn parent_origins(
        &self,
        fields: &OriginalFlowFields<'_, '_, 'source>,
        preview: &FieldOrigin,
    ) -> Result<FieldOrigins, CatalogError> {
        if !fields.collects_evidence() {
            return Ok(FieldOrigins::new());
        }
        let index = handler_index(fields, self.handler)?;
        let mut origins = FieldOrigins::new();
        add(&mut origins, "/handlerIndex", index)?;
        add(&mut origins, "/templatePreShowObjectives", preview.clone())?;
        let selection = Selection::default();
        for (key, owner, field) in [
            ("/handler", self.handler, "debugName"),
            ("/handlerNotForRelease", self.handler, "notForRelease"),
            ("/handlerWorkInProgress", self.handler, "workInProgress"),
            ("/debugName", self.contract, "debugName"),
            ("/notForRelease", self.contract, "notForRelease"),
            ("/workInProgress", self.contract, "workInProgress"),
            ("/templateGuid", self.contract, "template"),
            ("/minStandingGuid", self.contract, "minStanding"),
            ("/maxStandingGuid", self.contract, "maxStanding"),
        ] {
            add(&mut origins, key, selection.scalar(fields, owner, field)?)?;
        }
        let (board, scope) = if let Some(local) = self.local {
            let board = local.mission_board_availability().map_or_else(
                || local.default_availability().origin(),
                |value| value.origin(),
            );
            let scope = local.scope().map_or_else(
                || local.local_generator_params().origin(),
                |value| value.origin(),
            );
            (board.clone(), scope.clone())
        } else {
            (
                absent_board(fields, self.handler)?,
                selection.scalar(fields, self.handler, LOCAL_PARAMS)?,
            )
        };
        add(&mut origins, "/missionBoardAvailability", board)?;
        add(&mut origins, "/localGeneratorScope", scope)?;
        Ok(origins)
    }
}
