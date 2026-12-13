// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::{CancelToken, SourcedValue};
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::component::{self, Component, ComponentKey};
use super::number::Number;
use crate::catalog_queries::equipment::ship_systems::{ShieldGenerator, ShieldRange, ShieldStun};
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use crate::catalog_rows::staged::StagedCatalogTable;
use crate::resource_number::ResourceNumber;

pub(super) const PATH: &str = "configurations.shieldGenerators";

pub(super) fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
) -> Result<StagedCatalogTable, ReducedError> {
    parsed.with_shield_generators(CatalogRecordSelection::All, cancel, |snapshot| {
        component::stage_selected(PATH, &snapshot, scratch, cancel, Generator::read)
    })?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Generator<'read> {
    #[serde(flatten)]
    owner: Component<'read>,
    max_health: Cell<Number<'read>>,
    max_regen: Cell<Number<'read>>,
    downed_regen_delay: Cell<Number<'read>>,
    damaged_regen_delay: Cell<Number<'read>>,
    electrical_charge_damage_resistance: Cell<Number<'read>>,
    shield_resistance: Cell<Vec<Cell<Range<'read>>>>,
    shield_absorption: Cell<Vec<Cell<Range<'read>>>>,
    stun_params: Cell<Stun<'read>>,
    decay_ratio: Cell<Number<'read>>,
    reserve_pool_initial_health_ratio: Cell<Number<'read>>,
    reserve_pool_max_health_ratio: Cell<Number<'read>>,
    reserve_pool_regen_rate_ratio: Cell<Number<'read>>,
    reserve_pool_drain_rate_ratio: Cell<Number<'read>>,
}

impl<'read> Generator<'read> {
    fn read(source: &'read ShieldGenerator<'_>) -> Result<Self, ReducedError> {
        ComponentKey::read(source.owner(), PATH)?;
        Ok(Self {
            owner: source.owner().into(),
            max_health: quantity(source.max_health())?,
            max_regen: quantity(source.max_regen())?,
            downed_regen_delay: quantity(source.downed_regen_delay())?,
            damaged_regen_delay: quantity(source.damaged_regen_delay())?,
            electrical_charge_damage_resistance: quantity(
                source.electrical_charge_damage_resistance(),
            )?,
            shield_absorption: completeness::list(PATH, source.shield_absorption(), Range::read)?,
            stun_params: completeness::cell(PATH, source.stun_params())?.try_map(Stun::read)?,
            decay_ratio: quantity(source.decay_ratio())?,
            reserve_pool_initial_health_ratio: quantity(
                source.reserve_pool_initial_health_ratio(),
            )?,
            reserve_pool_max_health_ratio: quantity(source.reserve_pool_max_health_ratio())?,
            reserve_pool_regen_rate_ratio: quantity(source.reserve_pool_regen_rate_ratio())?,
            reserve_pool_drain_rate_ratio: quantity(source.reserve_pool_drain_rate_ratio())?,
            shield_resistance: completeness::list(PATH, source.shield_resistance(), Range::read)?,
        })
    }
}

#[derive(Serialize)]
struct Range<'read> {
    min: Cell<Number<'read>>,
    max: Cell<Number<'read>>,
}

impl<'read> Range<'read> {
    fn read(source: &'read ShieldRange<'_>) -> Result<Self, ReducedError> {
        Ok(Self {
            min: quantity(source.min())?,
            max: quantity(source.max())?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Stun<'read> {
    min_alpha_damage_ratio: Cell<Number<'read>>,
    max_alpha_damage_ratio: Cell<Number<'read>>,
    min_stun_time: Cell<Number<'read>>,
    max_stun_time: Cell<Number<'read>>,
}

impl<'read> Stun<'read> {
    fn read(source: &'read ShieldStun<'_>) -> Result<Self, ReducedError> {
        Ok(Self {
            min_alpha_damage_ratio: quantity(source.min_alpha_damage_ratio())?,
            max_alpha_damage_ratio: quantity(source.max_alpha_damage_ratio())?,
            min_stun_time: quantity(source.min_stun_time())?,
            max_stun_time: quantity(source.max_stun_time())?,
        })
    }
}

fn quantity(source: &SourcedValue<ResourceNumber>) -> Result<Cell<Number<'_>>, ReducedError> {
    Ok(completeness::cell(PATH, source)?.map(Number::from))
}
