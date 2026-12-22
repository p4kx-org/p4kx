// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::{CancelToken, SourcedValue};
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::damage::Damage;
use super::loadout_fields::{self, Scalar};
use super::record_identity::RecordIdentity;
use super::record_targets::RecordTargets;
use crate::catalog_queries::equipment::AmmoDefinition;
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use crate::catalog_rows::staged::{StagedCatalogRows, StagedCatalogTable};
use crate::catalog_v3::ammo_definition::{
    AmmoPenetration, AuthoredDamage, AuthoredProjectile, ProjectileDamage,
};

pub(super) const PATH: &str = "definitions.ammoDefinitions";

pub(super) fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
) -> Result<(StagedCatalogTable, RecordTargets), ReducedError> {
    parsed.with_ammo_definitions(CatalogRecordSelection::All, cancel, |snapshot| {
        let availability = snapshot.availability();
        completeness::inventory(PATH, availability, snapshot.coverage())?;
        let mut rows = StagedCatalogRows::new(scratch, cancel);
        let mut targets = RecordTargets::default();
        for original in snapshot.rows() {
            targets.insert(PATH, original.source())?;
            rows.append(&Ammunition::read(original)?)?;
        }
        let table = rows.finish(availability)?;
        completeness::rows(PATH, snapshot.rows().len(), table.len())?;
        Ok((table, targets))
    })?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Ammunition<'read> {
    #[serde(flatten)]
    identity: RecordIdentity<'read>,
    projectile_params: Cell<Projectile>,
}

impl<'read> Ammunition<'read> {
    fn read(original: &'read AmmoDefinition<'_>) -> Result<Self, ReducedError> {
        let header = original.source();
        completeness::value(PATH, &header.guid)?;
        completeness::value(PATH, header.record_index())?;
        completeness::value(PATH, header.class_name())?;
        completeness::value(PATH, header.record_path())?;
        Ok(Self {
            identity: header.into(),
            projectile_params: completeness::cell(PATH, original.projectile())?
                .try_map(Projectile::read)?,
        })
    }
}

#[derive(Serialize)]
struct Projectile {
    kind: ProjectileKind,
}

impl Projectile {
    fn read(original: &AuthoredProjectile<'_>) -> Result<Self, ReducedError> {
        let kind = match original.damage() {
            ProjectileDamage::Base => ProjectileKind::Base,
            ProjectileDamage::Bullet(bullet) => ProjectileKind::Bullet {
                value: Box::new(Bullet {
                    direct: DirectDamage::read(bullet.damage(), &bullet.penetration_params)?,
                    damage_drop_params: completeness::cell(PATH, &bullet.damage_drop_params)?
                        .try_map(|drop| {
                            Ok::<_, ReducedError>(Falloff {
                                min_distance: Damage::cell(PATH, &drop.damage_drop_min_distance)?,
                                per_meter: Damage::cell(PATH, &drop.damage_drop_per_meter)?,
                                min_damage: Damage::cell(PATH, &drop.damage_drop_min_damage)?,
                            })
                        })?,
                    pierceability_params: completeness::cell(PATH, &bullet.pierceability_params)?
                        .try_map(|pierce| {
                        Ok::<_, ReducedError>(Pierce {
                            max_penetration_thickness: loadout_fields::scalar(
                                PATH,
                                &pierce.max_penetration_thickness,
                            )?,
                        })
                    })?,
                }),
            },
            ProjectileDamage::Tachyon(tachyon) => ProjectileKind::Tachyon {
                value: Box::new(DirectDamage::read(
                    tachyon.damage(),
                    &tachyon.penetration_params,
                )?),
            },
            ProjectileDamage::Countermeasure => ProjectileKind::Countermeasure,
        };
        Ok(Self { kind })
    }
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum ProjectileKind {
    Base,
    Bullet { value: Box<Bullet> },
    Tachyon { value: Box<DirectDamage> },
    Countermeasure,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Bullet {
    #[serde(flatten)]
    direct: DirectDamage,
    damage_drop_params: Cell<Falloff>,
    pierceability_params: Cell<Pierce>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Falloff {
    #[serde(rename = "damageDropMinDistance")]
    min_distance: Cell<Damage>,
    #[serde(rename = "damageDropPerMeter")]
    per_meter: Cell<Damage>,
    #[serde(rename = "damageDropMinDamage")]
    min_damage: Cell<Damage>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Pierce {
    max_penetration_thickness: Scalar,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Penetration {
    base_penetration_distance: Scalar,
    near_radius: Scalar,
    far_radius: Scalar,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DirectDamage {
    damage: Cell<Damage>,
    penetration_params: Cell<Penetration>,
}

impl DirectDamage {
    fn read(
        original: &SourcedValue<AuthoredDamage<'_>>,
        penetration: &SourcedValue<AmmoPenetration>,
    ) -> Result<Self, ReducedError> {
        Ok(Self {
            damage: Damage::cell(PATH, original)?,
            penetration_params: completeness::cell(PATH, penetration)?.try_map(|params| {
                Ok::<_, ReducedError>(Penetration {
                    base_penetration_distance: loadout_fields::scalar(
                        PATH,
                        &params.base_penetration_distance,
                    )?,
                    near_radius: loadout_fields::scalar(PATH, &params.near_radius)?,
                    far_radius: loadout_fields::scalar(PATH, &params.far_radius)?,
                })
            })?,
        })
    }
}
