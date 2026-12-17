// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, DataForgeEntry};

use super::{ComponentDefinitionSnapshot, Query};
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use crate::catalog_v3::component_definition_sources::InteractionConditionPresetRecords;
use crate::catalog_v3::interaction_conditions::presets::InteractionConditionPreset;

definition_query!(
    InteractionConditionPresetRecords, InteractionConditionPreset, InteractionConditionPresetSnapshot,
    with_interaction_condition_presets, with_interaction_condition_presets_from,
    CatalogLanguageSelection::Selected(&[]);
);
