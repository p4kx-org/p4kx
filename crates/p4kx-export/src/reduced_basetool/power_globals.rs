// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::CancelToken;
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::component;
use super::loadout_fields::{self, Scalar};
use super::record_identity::RecordIdentity;
use crate::catalog_queries::equipment::resource_network::{
    DefaultPowerDistribution, PowerModifier, PowerParameters, ResourceNetworkGlobal,
};
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use crate::catalog_rows::staged::StagedCatalogTable;

pub(super) const PATH: &str = "definitions.resourceNetworkGlobals";

pub(super) fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
) -> Result<StagedCatalogTable, ReducedError> {
    parsed.with_resource_network_globals(CatalogRecordSelection::All, cancel, |snapshot| {
        component::stage_selected(PATH, &snapshot, scratch, cancel, Global::read)
    })?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Global<'read> {
    #[serde(flatten)]
    identity: RecordIdentity<'read>,
    default_power_distribution_params: Cell<Distribution<'read>>,
    power_params: Cell<Power<'read>>,
    max_power_to_coolant_ratio: Scalar,
    power_base_conversion_rate: Scalar,
}

impl<'read> Global<'read> {
    fn read(original: &'read ResourceNetworkGlobal<'_>) -> Result<Self, ReducedError> {
        let header = original.source();
        completeness::value(PATH, &header.guid)?;
        completeness::value(PATH, header.record_index())?;
        completeness::value(PATH, header.class_name())?;
        completeness::value(PATH, header.record_path())?;
        Ok(Self {
            identity: header.into(),
            default_power_distribution_params: completeness::cell(
                PATH,
                original.default_power_distribution_params(),
            )?
            .try_map(Distribution::read)?,
            power_params: completeness::cell(PATH, original.power_params())?
                .try_map(Power::read)?,
            max_power_to_coolant_ratio: loadout_fields::scalar(
                PATH,
                original.max_power_to_coolant_ratio(),
            )?,
            power_base_conversion_rate: loadout_fields::scalar(
                PATH,
                original.power_base_conversion_rate(),
            )?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Distribution<'read> {
    power_dist_pools_fill_min: Cell<&'read bool>,
    power_dist_cooler_min: Scalar,
    power_dist_pools_proportion: Scalar,
    pool_default_weapons: Scalar,
    pool_default_engines: Scalar,
    pool_default_shields: Scalar,
}

impl<'read> Distribution<'read> {
    fn read(original: &'read DefaultPowerDistribution<'_>) -> Result<Self, ReducedError> {
        Ok(Self {
            power_dist_pools_fill_min: completeness::cell(
                PATH,
                original.power_dist_pools_fill_min(),
            )?,
            power_dist_cooler_min: loadout_fields::scalar(PATH, original.power_dist_cooler_min())?,
            power_dist_pools_proportion: loadout_fields::scalar(
                PATH,
                original.power_dist_pools_proportion(),
            )?,
            pool_default_weapons: loadout_fields::scalar(PATH, original.pool_default_weapons())?,
            pool_default_engines: loadout_fields::scalar(PATH, original.pool_default_engines())?,
            pool_default_shields: loadout_fields::scalar(PATH, original.pool_default_shields())?,
        })
    }
}

#[derive(Serialize)]
struct Power<'read> {
    modifiers: Cell<Vec<Cell<Modifier<'read>>>>,
}

impl<'read> Power<'read> {
    fn read(original: &'read PowerParameters<'_>) -> Result<Self, ReducedError> {
        Ok(Self {
            modifiers: completeness::list(PATH, original.modifiers(), Modifier::read)?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Modifier<'read> {
    source_type: Cell<&'read str>,
    additive_modifier: Cell<&'read i32>,
}

impl<'read> Modifier<'read> {
    fn read(original: &'read PowerModifier<'_>) -> Result<Self, ReducedError> {
        Ok(Self {
            source_type: completeness::cell(PATH, original.source_type())?.map(|s| *s),
            additive_modifier: completeness::cell(PATH, original.additive_modifier())?,
        })
    }
}
