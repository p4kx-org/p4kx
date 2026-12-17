// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Projects the throttle, ore filter and modifiers of each physical mining laser.

use std::path::Path;

use p4kx_extraction::{CancelToken, SourcedValue};
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::component::{self, Component, ComponentKey};
use super::number::Number;
use super::record_targets::RecordTargets;
use crate::catalog_queries::equipment::mining_tools::{
    FloatModifier, MiningFilter, MiningLaser, MiningModifiers,
};
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use crate::catalog_rows::staged::StagedCatalogTable;

pub(super) const PATH: &str = "configurations.miningLasers";

pub(super) fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
    items: &RecordTargets,
) -> Result<StagedCatalogTable, ReducedError> {
    parsed.with_mining_lasers(CatalogRecordSelection::All, cancel, |snapshot| {
        component::stage_filtered(PATH, &snapshot, scratch, cancel, |row| {
            let key = ComponentKey::read(row.owner(), PATH)?;
            if !items.contains_index(key.record) {
                return Ok(None);
            }
            items.verify(PATH, key.record, key.guid.get())?;
            Laser::read(row).map(Some)
        })
    })?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Laser<'read> {
    #[serde(flatten)]
    owner: Component<'read>,
    throttle_lerp_speed: Cell<Number<'static>>,
    throttle_minimum: Cell<Number<'static>>,
    uses_power_throttle: Cell<&'read bool>,
    mining_laser_modifiers: Cell<Modifiers<'read>>,
    filter_params: Cell<Filter<'read>>,
}

impl<'read> Laser<'read> {
    fn read(source: &'read MiningLaser<'_>) -> Result<Self, ReducedError> {
        Ok(Self {
            owner: source.owner().into(),
            throttle_lerp_speed: completeness::cell(PATH, source.throttle_lerp_speed())?
                .map(Number::from),
            throttle_minimum: completeness::cell(PATH, source.throttle_minimum())?
                .map(Number::from),
            uses_power_throttle: completeness::cell(PATH, source.uses_power_throttle())?,
            mining_laser_modifiers: completeness::cell(PATH, source.mining_laser_modifiers())?
                .try_map(Modifiers::read)?,
            filter_params: completeness::cell(PATH, source.filter_params())?
                .try_map(Filter::read)?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Modifiers<'read> {
    is_optimal_rate_good: Cell<&'read bool>,
    laser_instability: Cell<Modifier<'read>>,
    optimal_charge_window_size_modifier: Cell<Modifier<'read>>,
    resistance_modifier: Cell<Modifier<'read>>,
    shatterdamage_modifier: Cell<Modifier<'read>>,
    cluster_factor_modifier: Cell<Modifier<'read>>,
    optimal_charge_window_rate_modifier: Cell<Modifier<'read>>,
    catastrophic_charge_window_rate_modifier: Cell<Modifier<'read>>,
}

impl<'read> Modifiers<'read> {
    fn read(source: &'read MiningModifiers<'_>) -> Result<Self, ReducedError> {
        Ok(Self {
            is_optimal_rate_good: completeness::cell(PATH, source.is_optimal_rate_good())?,
            laser_instability: modifier(source.laser_instability())?,
            optimal_charge_window_size_modifier: modifier(
                source.optimal_charge_window_size_modifier(),
            )?,
            resistance_modifier: modifier(source.resistance_modifier())?,
            shatterdamage_modifier: modifier(source.shatterdamage_modifier())?,
            cluster_factor_modifier: modifier(source.cluster_factor_modifier())?,
            optimal_charge_window_rate_modifier: modifier(
                source.optimal_charge_window_rate_modifier(),
            )?,
            catastrophic_charge_window_rate_modifier: modifier(
                source.catastrophic_charge_window_rate_modifier(),
            )?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Filter<'read> {
    filter_modifier: Cell<Modifier<'read>>,
}

impl<'read> Filter<'read> {
    fn read(source: &'read MiningFilter<'_>) -> Result<Self, ReducedError> {
        Ok(Self {
            filter_modifier: modifier(source.filter_modifier())?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Modifier<'read> {
    source_type: Cell<&'read str>,
    value: Cell<Number<'static>>,
}

fn modifier<'read>(
    source: &'read SourcedValue<FloatModifier<'_>>,
) -> Result<Cell<Modifier<'read>>, ReducedError> {
    completeness::cell(PATH, source)?.try_map(|entry| {
        Ok(Modifier {
            source_type: completeness::cell(PATH, entry.source().source_type())?.map(|name| *name),
            value: completeness::cell(PATH, entry.value())?.map(Number::from),
        })
    })
}
