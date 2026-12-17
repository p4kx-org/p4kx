// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use schemars::JsonSchema;
use serde::Serialize;

use super::authored_fields::Observed;
use super::catalog_unit_source::UnitSource;
use super::interaction_source::{InteractionList, RecordLinks, original};
use crate::CatalogError;
use crate::catalog_record_reference::CatalogRecordReference;
use crate::schema_fields::every_field_required;
use crate::source_fields::FieldError;
use crate::source_value_catalog::SourceRecordReference;

#[path = "interaction_condition_preset.rs"]
pub(crate) mod presets;

/// Original condition presets and both ordered authored predicate lists.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct InteractionConditions<'source> {
    #[serde(flatten)]
    source: UnitSource<'source>,
    #[schemars(with = "SourcedValue<Vec<SourcedValue<CatalogRecordReference>>>")]
    preset_list: RecordLinks<'source>,
    condition_params: InteractionList<UnitSource<'source>>,
    condition_to_hide_params: InteractionList<UnitSource<'source>>,
}

impl<'source> InteractionConditions<'source> {
    /// Borrows ordered references to separately declared condition presets.
    #[must_use]
    pub const fn preset_list(
        &self,
    ) -> &SourcedValue<Vec<SourcedValue<Box<SourceRecordReference<'source>>>>> {
        &self.preset_list
    }

    /// Borrows inline conditions in authored order, including null slots.
    #[must_use]
    pub const fn condition_params(&self) -> &SourcedValue<Vec<SourcedValue<UnitSource<'source>>>> {
        &self.condition_params
    }

    /// Borrows inline hiding predicates without evaluating them.
    #[must_use]
    pub const fn condition_to_hide_params(
        &self,
    ) -> &SourcedValue<Vec<SourcedValue<UnitSource<'source>>>> {
        &self.condition_to_hide_params
    }

    pub(super) fn read(
        source: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let preset_list = source.record_link_array_to("presetList", presets::SOURCE_TYPE, notes)?;
        let condition_params = source.strong_pointer_family_array_to(
            "conditionParams",
            presets::CONDITION_TYPE,
            notes,
            original,
        )?;
        let condition_to_hide_params = source.strong_pointer_family_array_to(
            "conditionToHideParams",
            presets::CONDITION_TYPE,
            notes,
            original,
        )?;
        let source = UnitSource::read(
            source,
            [
                ("presetList", preset_list.state()),
                ("conditionParams", condition_params.state()),
                ("conditionToHideParams", condition_to_hide_params.state()),
            ],
        )?;
        Ok(Self {
            source,
            preset_list,
            condition_params,
            condition_to_hide_params,
        })
    }
}
