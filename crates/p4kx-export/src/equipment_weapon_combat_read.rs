// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, DataForge, RecordTree};

use super::projectile_ammo_read::{self, ProjectileAmmoOwner, ProjectileInputs};
use super::weapon_rows::DependencyReport;
use crate::CatalogError;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_queries::CatalogRecordCoverage;
use crate::catalog_read::scoped_source_read::ScopedSourceRead;
use crate::catalog_v3::catalog_ammo_bindings::AmmoBinding;
use crate::catalog_v3::catalog_weapon_actions::{ActionScope, WeaponActions};
use crate::catalog_v3::catalog_weapon_projectile_ammo::OwnerDeclaration;
use crate::catalog_v3::weapon_combat_base::{self, WeaponCombatBase};
use crate::record_observation::RecordObservation;

/// Canonical combat modes and reached ammunition of one physical Item.
#[derive(Debug)]
#[non_exhaustive]
pub struct WeaponCombatOwner<'source, Report = CatalogRecordCoverage> {
    /// The original fire-action slots and their combat outcomes in Catalog order.
    pub combat_bases: Vec<WeaponCombatBase<'source>>,
    /// The same read's projectile routes, reached Ammo and dependency diagnostics.
    pub projectile_ammo: ProjectileAmmoOwner<'source, Report>,
}

pub(super) fn read<'source, Report: DependencyReport>(
    forge: &'source DataForge<'source>,
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<Vec<WeaponCombatOwner<'source, Report>>>, CatalogError> {
    Ok(prepare(
        forge,
        tree,
        projection,
        admission,
        cancel,
        ActionScope::FireSlots,
    )?
    .map(|read| {
        (!read.bases.is_empty())
            .then(|| read.into_owner())
            .into_iter()
            .collect()
    }))
}

struct PreparedCombat<'source> {
    bases: Vec<WeaponCombatBase<'source>>,
    inputs: ProjectileInputs<'source>,
}

impl<'source> PreparedCombat<'source> {
    fn into_owner<Report: DependencyReport>(self) -> WeaponCombatOwner<'source, Report> {
        WeaponCombatOwner {
            combat_bases: self.bases,
            projectile_ammo: self.inputs.into_owner(),
        }
    }
}

fn prepare<'source>(
    forge: &'source DataForge<'source>,
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
    scope: ActionScope,
) -> Result<ScopedSourceRead<PreparedCombat<'source>>, CatalogError> {
    let read =
        projectile_ammo_read::read_inputs(forge, tree, projection, admission, cancel, scope)?;
    let combat_bases = weapon_combat_base::rows(
        &projection.origins().uses,
        &read.value.actions,
        &read.value.selections,
        &read.value.ammunition,
        cancel,
        scope,
    )?;
    Ok(read.map(|inputs| PreparedCombat {
        bases: combat_bases,
        inputs,
    }))
}

pub(crate) struct CombinedWeaponOwner<'source> {
    pub(crate) bindings: Vec<AmmoBinding<'source>>,
    pub(crate) actions: Vec<WeaponActions<'source>>,
    pub(crate) declarations: Vec<OwnerDeclaration>,
    pub(crate) combat: WeaponCombatOwner<'source>,
}

pub(super) fn read_combined<'source>(
    forge: &'source DataForge<'source>,
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<ScopedSourceRead<Vec<CombinedWeaponOwner<'source>>>, CatalogError> {
    Ok(prepare(
        forge,
        tree,
        projection,
        admission,
        cancel,
        ActionScope::WithChildren,
    )?
    .map(|mut read| {
        (!(read.inputs.actions.is_empty() && read.inputs.selections.is_empty()))
            .then(|| CombinedWeaponOwner {
                bindings: std::mem::take(&mut read.inputs.bindings),
                actions: std::mem::take(&mut read.inputs.actions),
                declarations: std::mem::take(&mut read.inputs.declarations),
                combat: read.into_owner(),
            })
            .into_iter()
            .collect()
    }))
}
