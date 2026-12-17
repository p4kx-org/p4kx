// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Joins streamed item loadouts to the original component declarations before staging.

use std::collections::HashMap;
use std::collections::HashSet;

use p4kx_extraction::CancelToken;
use p4kx_extraction::Guid;

use super::Container;
use super::FullReport;
use super::UnplacedReason;
use crate::CatalogError;
use crate::ExportAccountingError;
use crate::catalog_query_session;
use crate::catalog_v3::catalog_ammo_bindings::AmmoBinding;
use crate::catalog_v3::catalog_ammo_bindings::ContainerAmmoSlots;
use crate::catalog_v3::catalog_ammo_bindings::WeaponMagazineSlots;
use crate::contract_loadout::Loadout;

pub(crate) struct AttachmentIndex<'rows, 'source> {
    weapons: HashMap<u32, Vec<&'rows mut WeaponMagazineSlots<'source>>>,
    containers: HashMap<u32, Option<&'rows ContainerAmmoSlots<'source>>>,
}

impl<'rows, 'source> AttachmentIndex<'rows, 'source> {
    pub(crate) fn new(
        bindings: &'rows mut [AmmoBinding<'source>],
        cancel: Option<&CancelToken>,
    ) -> Result<Self, CatalogError> {
        let mut index = Self {
            weapons: HashMap::new(),
            containers: HashMap::new(),
        };
        for binding in bindings {
            catalog_query_session::checkpoint(cancel)?;
            let record = binding
                .owner()
                .record_index()
                .value()
                .copied()
                .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
            match binding {
                AmmoBinding::WeaponMagazineSlots { value } => {
                    index.weapons.entry(record).or_default().push(value);
                }
                AmmoBinding::ContainerSlots { value } => {
                    index
                        .containers
                        .entry(record)
                        .and_modify(|slot| *slot = None)
                        .or_insert(Some(value));
                }
            }
        }
        Ok(index)
    }

    pub(crate) fn observe(
        &mut self,
        row: &Loadout,
        known: &HashSet<Guid>,
    ) -> Result<(), CatalogError> {
        let Some(weapons) = self.weapons.remove(&row.root_record_index) else {
            return Ok(());
        };
        for weapon in weapons {
            weapon.attachments = FullReport::read(weapon, row, |record, target| {
                Ok(match self.containers.get(&record) {
                    None if target
                        .target_guid()
                        .value()
                        .is_some_and(|guid| !known.contains(&guid.get())) =>
                    {
                        Container::Unplaced(UnplacedReason::OutsideScope)
                    }
                    None => Container::Absent,
                    Some(None) => Container::Unplaced(UnplacedReason::AmbiguousContainer),
                    Some(Some(slots)) => Container::from_slots(slots),
                })
            })?;
        }
        Ok(())
    }
}
