// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::resource_float::ResourceFloat32;
use p4kx_extraction::SourcedValue;

use super::super::{
    InventoryContainerDefinition, InventoryContainerType, InventoryVector3, ResourceCapacity,
};
use super::StorageOccupancy;
use super::fit::{StorageFootprint, StorageSpace};
use super::storage_field::{Marker, StorageField};

const MICRO_PER_SCU: f64 = 1_000_000.0;
const MICRO_PER_CENTI: f64 = 10_000.0;

impl StorageOccupancy<'_> {
    /// Extracts physical measurements for a later arithmetic comparison.
    #[must_use]
    pub fn footprint(&self) -> StorageFootprint {
        StorageFootprint {
            volume_micro_scu: volume(self.occupancy.volume(), Marker::EMPTY),
            dimensions: dimensions(self.occupancy.dimensions()),
        }
    }
}

impl InventoryContainerDefinition<'_> {
    /// Extracts the capacity, interior dimensions and exclusion coverage.
    #[must_use]
    pub fn storage_space(&self) -> StorageSpace {
        let policy = self.inventory_type();
        let mut marker = Marker::of(policy);
        let closed = match policy.value() {
            Some(InventoryContainerType::Closed { source, capacity }) => {
                marker = marker.combine(Marker::of(source.source_type()));
                Some(capacity)
            }
            Some(InventoryContainerType::Open { source }) => {
                marker = marker.combine(Marker::of(source.source().source_type()));
                None
            }
            Some(
                InventoryContainerType::Base { source }
                | InventoryContainerType::UnknownType { source },
            ) => {
                marker = marker.combine(Marker::of(source.source_type()));
                None
            }
            None => None,
        };
        let capacity_micro_scu =
            closed.map_or_else(|| marker.bind(None), |field| volume(field, marker));
        let no_declared_exclusions = if closed.is_some() {
            let excluded = self.excluded_item_sub_types();
            marker
                .combine(Marker::of(excluded))
                .bind(excluded.value().is_some_and(Vec::is_empty))
        } else {
            marker.bind(false)
        };
        StorageSpace {
            capacity_micro_scu,
            interior: dimensions(self.interior_dimensions()),
            no_declared_exclusions,
        }
    }
}

pub(super) fn usable_volume(value: f64) -> Option<f64> {
    (value.is_finite() && value >= 0.0).then_some(value)
}

pub(super) fn usable_dimensions(sizes: &[f32; 3]) -> bool {
    sizes
        .iter()
        .all(|&length| length.is_finite() && length > 0.0)
}

fn volume(
    field: &SourcedValue<ResourceCapacity<'_>>,
    selector: Marker,
) -> StorageField<Option<f64>> {
    let marker = selector.combine(Marker::of(field));
    let Some(capacity) = field.value() else {
        return marker.bind(None);
    };
    let marker = marker.combine(Marker::of(capacity.source().source_type()));
    let (amount, value) = match capacity {
        ResourceCapacity::StandardCargoUnit {
            standard_cargo_units,
            ..
        } => (
            Marker::of(standard_cargo_units),
            standard_cargo_units
                .value()
                .and_then(ResourceFloat32::finite)
                .map(|v| f64::from(v) * MICRO_PER_SCU),
        ),
        ResourceCapacity::CentiCargoUnit { centi_scu, .. } => (
            Marker::of(centi_scu),
            centi_scu.value().map(|v| f64::from(*v) * MICRO_PER_CENTI),
        ),
        ResourceCapacity::MicroCargoUnit { micro_scu, .. } => (
            Marker::of(micro_scu),
            micro_scu.value().copied().map(f64::from),
        ),
        _ => return marker.bind(None),
    };
    marker.combine(amount).bind(value.and_then(usable_volume))
}

fn dimensions(field: &SourcedValue<InventoryVector3<'_>>) -> StorageField<Option<[f32; 3]>> {
    let mut marker = Marker::of(field);
    let Some(vector) = field.value() else {
        return marker.bind(None);
    };
    let mut sizes = [0.0; 3];
    for (size, axis) in sizes.iter_mut().zip([vector.x(), vector.y(), vector.z()]) {
        marker = marker.combine(Marker::of(axis));
        let Some(value) = axis.value().and_then(ResourceFloat32::finite) else {
            return marker.bind(None);
        };
        *size = value;
    }
    marker.bind(usable_dimensions(&sizes).then_some(sizes))
}
