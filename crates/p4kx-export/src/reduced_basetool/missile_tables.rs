// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::{CancelToken, SourcedValue};
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::component::{Component, ComponentKey};
use super::damage::Damage;
use super::number::Number;
use super::record_targets::RecordTargets;
use crate::catalog_queries::equipment::ordnance::{
    ExplosionParameters, ExplosiveConfiguration, MissileConfiguration, MissileGuidance,
    MissileTargeting, OrdnanceFields,
};
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use crate::catalog_rows::staged::{StagedCatalogRows, StagedCatalogTable};
use crate::resource_float::ResourceFloat32;

pub(super) const CONFIGS: &str = "configurations.missileConfigurations";
pub(super) const EXPLOSIVES: &str = "configurations.explosives";

pub(super) fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
    items: &RecordTargets,
) -> Result<(StagedCatalogTable, StagedCatalogTable), ReducedError> {
    let (configs, keys) =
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
            Ok::<_, ReducedError>((rows.finish(snapshot.availability())?, keys))
        })??;
    let payloads = parsed.with_explosives(CatalogRecordSelection::All, cancel, |snapshot| {
        completeness::inventory(EXPLOSIVES, snapshot.availability(), snapshot.coverage())?;
        let mut rows = StagedCatalogRows::new(scratch, cancel);
        // Both readers preserve physical Record and component order.
        let mut expected = keys.into_iter();
        for source in snapshot.rows() {
            let Some(ExplosiveConfiguration::Missile { value }) = source.configuration().value()
            else {
                continue;
            };
            if expected.next() != Some(ComponentKey::read(source.owner(), EXPLOSIVES)?) {
                return Err(ReducedError::IncompleteScope(EXPLOSIVES));
            }
            rows.append(&Payload {
                owner: source.owner().into(),
                configuration: completeness::cell(EXPLOSIVES, source.configuration())?
                    .try_map(|_| Variant::read(value))?,
            })?;
        }
        let table = rows.finish(snapshot.availability())?;
        completeness::rows(EXPLOSIVES, configs.len(), table.len())?;
        Ok(table)
    })??;
    Ok((configs, payloads))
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

#[derive(Serialize)]
struct Payload<'read> {
    #[serde(flatten)]
    owner: Component<'read>,
    configuration: Cell<Variant>,
}

#[derive(Serialize)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
enum Variant {
    Missile(Settings),
}

impl Variant {
    fn read(source: &OrdnanceFields<'_>) -> Result<Self, ReducedError> {
        Ok(Self::Missile(Settings {
            arm_time: number(EXPLOSIVES, source.arm_time())?,
            projectile_proximity: number(EXPLOSIVES, source.projectile_proximity())?,
            explosion_params: completeness::cell(EXPLOSIVES, source.explosion_params())?
                .try_map(Explosion::read)?,
        }))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    arm_time: Cell<Number<'static>>,
    projectile_proximity: Cell<Number<'static>>,
    explosion_params: Cell<Explosion>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Explosion {
    damage: Cell<Damage>,
    min_radius: Cell<Number<'static>>,
    max_radius: Cell<Number<'static>>,
    min_phys_radius: Cell<Number<'static>>,
    max_phys_radius: Cell<Number<'static>>,
}

impl Explosion {
    fn read(source: &ExplosionParameters<'_>) -> Result<Self, ReducedError> {
        let geometry = source.geometry();
        Ok(Self {
            damage: Damage::cell(EXPLOSIVES, source.damage())?,
            min_radius: number(EXPLOSIVES, geometry.min_radius())?,
            max_radius: number(EXPLOSIVES, geometry.max_radius())?,
            min_phys_radius: number(EXPLOSIVES, geometry.min_phys_radius())?,
            max_phys_radius: number(EXPLOSIVES, geometry.max_phys_radius())?,
        })
    }
}
