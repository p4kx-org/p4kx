// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde::Serialize;

use super::super::{
    InventoryContainerDefinition, InventoryContainerType, InventoryVector3, ResourceCapacity,
};
use super::StorageOccupancy;

const MICRO_PER_SCU: f64 = 1_000_000.0;
const MICRO_PER_CENTI: f64 = 10_000.0;

/// Item measurements that callers can keep after a storage visit.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct StorageFootprint {
    /// Original occupancy converted to micro-SCU when readable and nonnegative.
    pub volume_micro_scu: Option<f64>,
    /// Original positive x, y and z occupancy lengths, excluding UI overrides.
    pub dimensions: Option<[f32; 3]>,
}

impl StorageOccupancy<'_> {
    /// Extracts physical measurements for a later arithmetic comparison.
    #[must_use]
    pub fn footprint(&self) -> StorageFootprint {
        StorageFootprint {
            volume_micro_scu: self.occupancy.volume().value().and_then(volume),
            dimensions: self.occupancy.dimensions().value().and_then(dimensions),
        }
    }
}

/// Container measurements for comparing a proposed set against an empty container.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct StorageSpace {
    /// Closed capacity in micro-SCU when readable and nonnegative.
    pub capacity_micro_scu: Option<f64>,
    /// Original positive interior lengths in source axis order.
    pub interior: Option<[f32; 3]>,
    /// Whether the closed policy has a readable, empty excluded-type list.
    pub no_declared_exclusions: bool,
}

impl InventoryContainerDefinition<'_> {
    /// Extracts the capacity, interior dimensions and exclusion coverage.
    #[must_use]
    pub fn storage_space(&self) -> StorageSpace {
        let closed = match self.inventory_type().value() {
            Some(InventoryContainerType::Closed { capacity, .. }) => Some(capacity),
            _ => None,
        };
        StorageSpace {
            capacity_micro_scu: closed
                .and_then(|capacity| capacity.value())
                .and_then(volume),
            interior: self.interior_dimensions().value().and_then(dimensions),
            no_declared_exclusions: closed.is_some()
                && self
                    .excluded_item_sub_types()
                    .value()
                    .is_some_and(Vec::is_empty),
        }
    }
}

/// Axis assumption for a caller's arithmetic comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageOrientation {
    /// Keep the authored x, y and z axes.
    Fixed,
    /// Permit all axis permutations.
    QuarterTurns,
}

/// Result of comparing one numeric limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StorageComparison {
    /// All required values were readable and within this limit.
    Within,
    /// At least one known value exceeds this limit.
    Exceeded,
    /// Missing or invalid values prevent a conclusion.
    Unknown,
}

/// Independent reasons a proposed set may exceed storage limits.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct StorageCheck {
    /// Combined known volume versus the closed capacity.
    pub volume: StorageComparison,
    /// Each item's lengths versus the interior, independently of other items.
    pub dimensions: StorageComparison,
    /// Additional restrictions are present or their absence cannot be established.
    pub unchecked_restrictions: bool,
}

impl StorageCheck {
    /// Reports only arithmetic feasibility under the chosen axes, excluding packing and live state.
    #[must_use]
    pub const fn arithmetic(&self) -> StorageComparison {
        match (self.volume, self.dimensions) {
            (StorageComparison::Exceeded, _) | (_, StorageComparison::Exceeded) => {
                StorageComparison::Exceeded
            }
            (StorageComparison::Within, StorageComparison::Within)
                if !self.unchecked_restrictions =>
            {
                StorageComparison::Within
            }
            _ => StorageComparison::Unknown,
        }
    }
}

impl StorageSpace {
    /// Compares individual lengths and the summed volume, counting each supplied item once.
    #[must_use]
    pub fn check(
        &self,
        items: &[StorageFootprint],
        orientation: StorageOrientation,
    ) -> StorageCheck {
        let mut total = 0.0;
        let mut known = true;
        let mut lengths = StorageComparison::Within;
        let interior = self.interior.filter(usable_dimensions);
        for item in items {
            if let Some(value) = item.volume_micro_scu.and_then(usable_volume) {
                total += value;
            } else {
                known = false;
            }
            match (item.dimensions.filter(usable_dimensions), interior) {
                (Some(mut item), Some(mut space)) => {
                    if orientation == StorageOrientation::QuarterTurns {
                        item.sort_unstable_by(f32::total_cmp);
                        space.sort_unstable_by(f32::total_cmp);
                    }
                    if item
                        .into_iter()
                        .zip(space)
                        .any(|(value, limit)| value > limit)
                    {
                        lengths = StorageComparison::Exceeded;
                    }
                }
                _ if lengths == StorageComparison::Within => lengths = StorageComparison::Unknown,
                _ => {}
            }
        }
        let volume = match self.capacity_micro_scu.and_then(usable_volume) {
            Some(capacity) if total > capacity => StorageComparison::Exceeded,
            Some(_) if known => StorageComparison::Within,
            _ => StorageComparison::Unknown,
        };
        StorageCheck {
            volume,
            dimensions: lengths,
            unchecked_restrictions: !self.no_declared_exclusions,
        }
    }
}

fn usable_volume(value: f64) -> Option<f64> {
    (value.is_finite() && value >= 0.0).then_some(value)
}

fn usable_dimensions(sizes: &[f32; 3]) -> bool {
    sizes
        .iter()
        .all(|&length| length.is_finite() && length > 0.0)
}

fn volume(capacity: &ResourceCapacity<'_>) -> Option<f64> {
    let value = match capacity {
        ResourceCapacity::StandardCargoUnit {
            standard_cargo_units,
            ..
        } => f64::from(standard_cargo_units.value()?.finite()?) * MICRO_PER_SCU,
        ResourceCapacity::CentiCargoUnit { centi_scu, .. } => {
            f64::from(*centi_scu.value()?) * MICRO_PER_CENTI
        }
        ResourceCapacity::MicroCargoUnit { micro_scu, .. } => f64::from(*micro_scu.value()?),
        _ => return None,
    };
    usable_volume(value)
}

fn dimensions(vector: &InventoryVector3<'_>) -> Option<[f32; 3]> {
    let sizes = [
        vector.x().value()?.finite()?,
        vector.y().value()?.finite()?,
        vector.z().value()?.finite()?,
    ];
    usable_dimensions(&sizes).then_some(sizes)
}

#[cfg(test)]
#[path = "equipment_storage_fit_tests.rs"]
mod tests;
