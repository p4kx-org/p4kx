// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::convert;

use p4kx_extraction::{CancelToken, EvidenceMode, Filter};

use super::owner_visit::EntityScope;
use super::read::Query;
use super::weapon_rows::{
    MagazineDependencies, MagazineResolutions, ProjectileAmmo, WeaponCombatBases,
};
use super::{
    EquipmentValueSummary, EquipmentValues, ProjectileAmmoOwner, WeaponCombatOwner,
    WeaponMagazineDependencyOwner, WeaponMagazineResolution, batch,
};
use crate::CatalogError;
use crate::catalog_queries::{CatalogRecordSelection, ValueSelection, ValuesOnly};

macro_rules! weapon_query {
    ($point:ident, $visitor:ident, $projector:ty, $row:ident $(<$report:ty>)?, $description:literal) => {
        #[doc = concat!("Supplies ", $description, " for one physical Item without optional evidence.")]
        ///
        /// # Errors
        /// Returns input, Archive-change or cancellation errors.
        pub fn $point<T>(
            &self,
            record_index: u32,
            cancel: Option<&CancelToken>,
            inspect: impl for<'source> FnOnce(EquipmentValues<'source, $row $(<'source, $report>)?>) -> T,
        ) -> Result<T, CatalogError> {
            batch::project::<$projector, T>(
                self,
                CatalogRecordSelection::RecordIndex(record_index),
                cancel,
                |batch, archive| Ok(inspect(batch.values(archive, cancel, convert::identity)?)),
            )
        }

        #[doc = concat!("Visits ", $description, " in physical Item order without optional evidence.")]
        ///
        /// # Errors
        /// Returns input, Archive-change, cancellation or visitor errors.
        pub fn $visitor<E: From<CatalogError>>(
            &self,
            selection: CatalogRecordSelection,
            cancel: Option<&CancelToken>,
            visit: impl for<'source> FnMut(
                u32,
                &EquipmentValues<'source, $row $(<'source, $report>)?>,
            ) -> Result<(), E>,
        ) -> Result<EquipmentValueSummary, E> {
            self.visit_equipment_values::<$projector, E>(
                selection,
                EntityScope::Items(None),
                cancel,
                visit,
            )
        }
    };
}

impl ValuesOnly<'_, '_> {
    weapon_query!(
        with_weapon_magazine_resolutions,
        visit_weapon_magazine_resolutions,
        MagazineResolutions,
        WeaponMagazineResolution,
        "primary magazine routes"
    );
    weapon_query!(
        with_projectile_ammo,
        visit_projectile_ammo,
        ProjectileAmmo<ValueSelection>,
        ProjectileAmmoOwner<ValueSelection>,
        "projectile routes, countermeasure emitters and reached ammunition"
    );
    weapon_query!(
        with_weapon_combat_bases,
        visit_weapon_combat_bases,
        WeaponCombatBases<ValueSelection>,
        WeaponCombatOwner<ValueSelection>,
        "combat modes and their projectile routes"
    );

    /// Supplies a selected Item's primary magazine route, linked rows and reached Ammo.
    /// The filter controls Item admission and the definition's selected or dependency role.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_weapon_magazine_dependencies<T>(
        &self,
        record_index: u32,
        filter: Option<&Filter>,
        cancel: Option<&CancelToken>,
        inspect: impl for<'source> FnOnce(
            EquipmentValues<'source, WeaponMagazineDependencyOwner<'source, ValueSelection>>,
        ) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            Query {
                archive,
                entry,
                forge,
                selection: CatalogRecordSelection::RecordIndex(record_index),
                languages: &[],
                cancel,
            }
            .project::<MagazineDependencies<ValueSelection>, T>(
                EvidenceMode::ValuesOnly,
                None,
                filter,
                |batch, _| Ok(inspect(batch.values(archive, cancel, convert::identity)?)),
            )
        })
    }
}

#[cfg(test)]
#[path = "equipment_weapon_values_tests.rs"]
mod tests;
