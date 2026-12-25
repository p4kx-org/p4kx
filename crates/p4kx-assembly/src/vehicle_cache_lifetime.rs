// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use p4kx_dataforge::{DataForge, Record};

use crate::entities;
use crate::resolver::LoadoutResolver;
use crate::spec::EntitySpec;

#[derive(Clone, Copy)]
pub(crate) enum VehicleRetention {
    Resolver,
    Owner,
}

#[derive(Debug)]
pub(crate) struct UnprefixedVehicleClasses {
    unique: HashMap<Box<str>, Option<u32>>,
}

impl UnprefixedVehicleClasses {
    pub(crate) fn read(forge: &DataForge<'_>) -> Self {
        let mut unique = HashMap::new();
        let records = forge.records().filter(entities::is_entity);
        for record in records {
            let Ok(name) = record.name() else {
                continue;
            };
            if entities::class_name_of(name).is_some() {
                continue;
            }
            let key = name.to_ascii_lowercase().into_boxed_str();
            match unique.entry(key) {
                Entry::Vacant(first) => {
                    first.insert(Some(record.index()));
                }
                Entry::Occupied(mut duplicate) => {
                    duplicate.insert(None);
                }
            }
        }
        Self { unique }
    }

    pub(crate) fn is_unique(&self, index: u32, cache_class: &str, prefixed: &[Record<'_>]) -> bool {
        match (self.unique.get(cache_class), prefixed) {
            (None, [only]) => only.index() == index,
            (Some(Some(only)), []) => *only == index,
            _ => false,
        }
    }
}

pub(crate) fn vehicle_cache_class(name: &str) -> &str {
    entities::class_name_of(name).unwrap_or(name)
}

impl LoadoutResolver<'_> {
    /// Releases materialized vehicle payloads after their only possible fleet use.
    /// Supply each physical root at most once and stop resolution at docked vehicles.
    #[doc(hidden)]
    #[must_use]
    pub const fn retiring_single_use_fleet_vehicles(mut self) -> Self {
        self.root_vehicle_retention = VehicleRetention::Owner;
        self
    }

    pub(crate) const fn vehicle_retention(
        &self,
        spec: &EntitySpec,
        is_root: bool,
    ) -> VehicleRetention {
        if self.stop_at_docked && is_root && spec.docked_vehicle {
            self.root_vehicle_retention
        } else {
            VehicleRetention::Resolver
        }
    }
}

#[cfg(test)]
#[path = "vehicle_cache_lifetime_tests.rs"]
mod tests;
