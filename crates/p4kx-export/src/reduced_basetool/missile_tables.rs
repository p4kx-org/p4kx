// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::CancelToken;
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::component::{Component, ComponentKey};
use super::loadout_fields::{self, Scalar};
use super::record_targets::RecordTargets;
use crate::catalog_queries::equipment::ordnance::{
    MissileConfiguration, MissileGuidance, MissileTargeting,
};
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use crate::catalog_rows::staged::{StagedCatalogRows, StagedCatalogTable};

pub(super) const CONFIGS: &str = "configurations.missileConfigurations";

pub(super) struct Configurations {
    pub(super) table: StagedCatalogTable,
    pub(super) slots: Vec<ComponentKey>,
}

/// Stages every missile configuration and returns the physical slots in row order.
pub(super) fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
    items: &RecordTargets,
) -> Result<Configurations, ReducedError> {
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
        Ok(Configurations {
            table: rows.finish(snapshot.availability())?,
            slots: keys,
        })
    })?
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
    linear_speed: Scalar,
    boost_phase_duration: Scalar,
    fuel_tank_size: Scalar,
}

impl Guidance {
    fn read(source: &MissileGuidance<'_>) -> Result<Self, ReducedError> {
        Ok(Self {
            linear_speed: loadout_fields::scalar(CONFIGS, source.linear_speed())?,
            boost_phase_duration: loadout_fields::scalar(CONFIGS, source.boost_phase_duration())?,
            fuel_tank_size: loadout_fields::scalar(CONFIGS, source.fuel_tank_size())?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Targeting<'read> {
    tracking_signal_type: Cell<&'read str>,
    lock_time: Scalar,
    lock_range_min: Scalar,
    lock_range_max: Scalar,
    locking_angle: Scalar,
}

impl<'read> Targeting<'read> {
    fn read(source: &MissileTargeting<'read>) -> Result<Self, ReducedError> {
        Ok(Self {
            tracking_signal_type: completeness::cell(CONFIGS, source.tracking_signal_type())?
                .map(|name| *name),
            lock_time: loadout_fields::scalar(CONFIGS, source.lock_time())?,
            lock_range_min: loadout_fields::scalar(CONFIGS, source.lock_range_min())?,
            lock_range_max: loadout_fields::scalar(CONFIGS, source.lock_range_max())?,
            locking_angle: loadout_fields::scalar(CONFIGS, source.locking_angle())?,
        })
    }
}
