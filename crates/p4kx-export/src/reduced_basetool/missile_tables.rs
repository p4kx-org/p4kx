// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::{CancelToken, SourcedValue};
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::component::{Component, ComponentKey};
use super::number::Number;
use super::record_targets::RecordTargets;
use crate::catalog_queries::equipment::ordnance::{
    MissileConfiguration, MissileGuidance, MissileTargeting,
};
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use crate::catalog_rows::staged::{StagedCatalogRows, StagedCatalogTable};
use crate::resource_float::ResourceFloat32;

pub(super) const CONFIGS: &str = "configurations.missileConfigurations";

/// Stages every missile configuration and returns the physical slots in row order.
pub(super) fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
    items: &RecordTargets,
) -> Result<(StagedCatalogTable, Vec<ComponentKey>), ReducedError> {
    parsed.with_missile_configurations(CatalogRecordSelection::All, cancel, |snapshot| {
        completeness::inventory(CONFIGS, snapshot.availability(), snapshot.coverage())?;
        let mut rows = StagedCatalogRows::new(scratch, cancel);
        let mut keys = Vec::new();
        keys.try_reserve(snapshot.rows().len())
            .map_err(crate::CatalogError::SourceUseAllocation)?;
        for source in snapshot.rows() {
            let key = ComponentKey::read(source.owner(), CONFIGS)?;
            items.verify(CONFIGS, key.record, key.guid.get())?;
            rows.append(&Configuration::read(source)?)?;
            keys.push(key);
        }
        Ok((rows.finish(snapshot.availability())?, keys))
    })?
}

fn number(
    path: &'static str,
    field: &SourcedValue<ResourceFloat32>,
) -> Result<Cell<Number<'static>>, ReducedError> {
    Ok(completeness::cell(path, field)?.map(Number::from))
}

#[derive(Serialize)]
struct Configuration<'read> {
    #[serde(flatten)]
    owner: Component<'read>,
    guidance: Cell<Guidance>,
    targeting: Cell<Targeting<'read>>,
}

impl<'read> Configuration<'read> {
    fn read(row: &'read MissileConfiguration<'_>) -> Result<Self, ReducedError> {
        Ok(Self {
            owner: row.owner().into(),
            guidance: completeness::cell(CONFIGS, row.guidance())?.try_map(Guidance::read)?,
            targeting: completeness::cell(CONFIGS, row.targeting())?.try_map(Targeting::read)?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Guidance {
    linear_speed: Cell<Number<'static>>,
    boost_phase_duration: Cell<Number<'static>>,
    fuel_tank_size: Cell<Number<'static>>,
}

impl Guidance {
    fn read(source: &MissileGuidance<'_>) -> Result<Self, ReducedError> {
        Ok(Self {
            linear_speed: number(CONFIGS, source.linear_speed())?,
            boost_phase_duration: number(CONFIGS, source.boost_phase_duration())?,
            fuel_tank_size: number(CONFIGS, source.fuel_tank_size())?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Targeting<'read> {
    tracking_signal_type: Cell<&'read str>,
    lock_time: Cell<Number<'static>>,
    lock_range_min: Cell<Number<'static>>,
    lock_range_max: Cell<Number<'static>>,
    locking_angle: Cell<Number<'static>>,
}

impl<'read> Targeting<'read> {
    fn read(source: &MissileTargeting<'read>) -> Result<Self, ReducedError> {
        Ok(Self {
            tracking_signal_type: completeness::cell(CONFIGS, source.tracking_signal_type())?
                .map(|name| *name),
            lock_time: number(CONFIGS, source.lock_time())?,
            lock_range_min: number(CONFIGS, source.lock_range_min())?,
            lock_range_max: number(CONFIGS, source.lock_range_max())?,
            locking_angle: number(CONFIGS, source.locking_angle())?,
        })
    }
}
