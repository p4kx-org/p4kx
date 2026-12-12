// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use super::{AlignmentDependency, AlignmentDependencyState, AlignmentRole};
use crate::{CatalogError, ExportAccountingError};

const MAX_RETAINED_SLOTS: usize = 16_384;

pub(super) struct OwnerProjection<T> {
    pub(super) state: AlignmentDependencyState,
    pub(super) owners: Option<Vec<T>>,
}

pub(super) enum ReachedOwners<T> {
    Cached,
    Local(OwnerProjection<T>),
}

pub(super) struct OwnerCoordinateCache<T> {
    entries: BTreeMap<u32, Box<[T]>>,
    remaining_slots: usize,
}

impl<T> OwnerCoordinateCache<T> {
    pub(super) const fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
            remaining_slots: MAX_RETAINED_SLOTS,
        }
    }

    fn retain(&mut self, record: u32, projection: OwnerProjection<T>) -> ReachedOwners<T> {
        // Charge both the map entry and its coordinates, including empty projections.
        match projection {
            OwnerProjection {
                state: AlignmentDependencyState::Complete,
                owners: Some(owners),
            } if owners.len() < self.remaining_slots => {
                self.remaining_slots -= owners.len() + 1;
                self.entries.insert(record, owners.into_boxed_slice());
                ReachedOwners::Cached
            }
            _ => ReachedOwners::Local(projection),
        }
    }

    pub(super) fn reach<'owner>(
        &'owner mut self,
        reached: &'owner mut BTreeMap<u32, ReachedOwners<T>>,
        record: u32,
        read: impl FnOnce() -> Result<OwnerProjection<T>, CatalogError>,
    ) -> Result<Option<&'owner [T]>, CatalogError> {
        let reached = match reached.entry(record) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let projection = if self.entries.contains_key(&record) {
                    ReachedOwners::Cached
                } else {
                    let projection = read()?;
                    self.retain(record, projection)
                };
                entry.insert(projection)
            }
        };
        match reached {
            ReachedOwners::Cached => self
                .entries
                .get(&record)
                .map(|owners| Some(owners.as_ref()))
                .ok_or_else(|| ExportAccountingError::ConflictingSourceDatum.into()),
            ReachedOwners::Local(projection) => Ok(projection.owners.as_deref()),
        }
    }
}

pub(super) fn dependencies<T>(
    reached: &BTreeMap<u32, ReachedOwners<T>>,
    role: AlignmentRole,
) -> impl Iterator<Item = AlignmentDependency> + '_ {
    reached
        .iter()
        .map(move |(&record_index, result)| AlignmentDependency {
            record_index,
            role,
            state: match result {
                ReachedOwners::Cached => AlignmentDependencyState::Complete,
                ReachedOwners::Local(projection) => projection.state,
            },
        })
}

#[cfg(test)]
#[path = "loadout_owner_coordinates_tests.rs"]
mod tests;
