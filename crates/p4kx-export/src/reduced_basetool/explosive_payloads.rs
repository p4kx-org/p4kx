// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Projects the arming and explosion settings of each physical missile and bomb.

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
    ExplosionParameters, Explosive, ExplosiveConfiguration, OrdnanceFields,
};
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use crate::catalog_rows::staged::{StagedCatalogRows, StagedCatalogTable};
use crate::catalog_v3::catalog_explosives;
use crate::resource_float::ResourceFloat32;

pub(super) const MISSILES: &str = "configurations.explosives";
pub(super) const BOMBS: &str = "configurations.bombs";
/// The scope that one pass over the explosives completes.
const PAYLOADS: &str = "configurations.explosives and configurations.bombs";

pub(super) struct Payloads {
    pub(super) missiles: StagedCatalogTable,
    pub(super) bombs: StagedCatalogTable,
}

/// Stages one missile row per configured missile slot and every bomb slot of an exported Item.
pub(super) fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
    items: &RecordTargets,
    configured: Vec<ComponentKey>,
) -> Result<Payloads, ReducedError> {
    let declared_bombs = parsed.project(cancel, |_, _, forge| {
        Ok(catalog_explosives::bomb_availability(forge))
    })?;
    parsed.with_explosives(CatalogRecordSelection::All, cancel, |snapshot| {
        completeness::inventory(PAYLOADS, snapshot.availability(), snapshot.coverage())?;
        completeness::inventory(BOMBS, declared_bombs, snapshot.coverage())?;
        let mut missiles = StagedCatalogRows::new(scratch, cancel);
        let mut bombs = StagedCatalogRows::new(scratch, cancel);
        let expected_missiles = configured.len();
        // Both readers preserve physical Record and component order.
        let mut expected = configured.into_iter();
        for source in snapshot.rows() {
            match source.configuration().value() {
                Some(ExplosiveConfiguration::Missile { value }) => {
                    if expected.next() != Some(ComponentKey::read(source.owner(), MISSILES)?) {
                        return Err(ReducedError::IncompleteScope(MISSILES));
                    }
                    missiles.append(&Payload::read(MISSILES, source, Variant::Missile, value)?)?;
                }
                Some(ExplosiveConfiguration::Bomb { value }) => {
                    let key = ComponentKey::read(source.owner(), BOMBS)?;
                    if !items.contains_index(key.record) {
                        continue;
                    }
                    items.verify(BOMBS, key.record, key.guid.get())?;
                    bombs.append(&Payload::read(
                        BOMBS,
                        source,
                        Variant::Bomb,
                        value.ordnance(),
                    )?)?;
                }
                _ => {}
            }
        }
        let missiles = missiles.finish(snapshot.availability())?;
        completeness::rows(MISSILES, expected_missiles, missiles.len())?;
        Ok(Payloads {
            missiles,
            bombs: bombs.finish(declared_bombs)?,
        })
    })?
}

#[derive(Serialize)]
struct Payload<'read> {
    #[serde(flatten)]
    owner: Component<'read>,
    configuration: Cell<Variant>,
}

impl<'read> Payload<'read> {
    fn read(
        path: &'static str,
        source: &'read Explosive<'_>,
        variant: fn(Settings) -> Variant,
        ordnance: &OrdnanceFields<'_>,
    ) -> Result<Self, ReducedError> {
        Ok(Self {
            owner: source.owner().into(),
            configuration: completeness::cell(path, source.configuration())?
                .try_map(|_| Settings::read(path, ordnance).map(variant))?,
        })
    }
}

#[derive(Serialize)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
enum Variant {
    Missile(Settings),
    Bomb(Settings),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    arm_time: Cell<Number<'static>>,
    projectile_proximity: Cell<Number<'static>>,
    explosion_params: Cell<Explosion>,
}

impl Settings {
    fn read(path: &'static str, source: &OrdnanceFields<'_>) -> Result<Self, ReducedError> {
        Ok(Self {
            arm_time: number(path, source.arm_time())?,
            projectile_proximity: number(path, source.projectile_proximity())?,
            explosion_params: completeness::cell(path, source.explosion_params())?
                .try_map(|explosion| Explosion::read(path, explosion))?,
        })
    }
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
    fn read(path: &'static str, source: &ExplosionParameters<'_>) -> Result<Self, ReducedError> {
        let geometry = source.geometry();
        Ok(Self {
            damage: Damage::cell(path, source.damage())?,
            min_radius: number(path, geometry.min_radius())?,
            max_radius: number(path, geometry.max_radius())?,
            min_phys_radius: number(path, geometry.min_phys_radius())?,
            max_phys_radius: number(path, geometry.max_phys_radius())?,
        })
    }
}

fn number(
    path: &'static str,
    field: &SourcedValue<ResourceFloat32>,
) -> Result<Cell<Number<'static>>, ReducedError> {
    Ok(completeness::cell(path, field)?.map(Number::from))
}
