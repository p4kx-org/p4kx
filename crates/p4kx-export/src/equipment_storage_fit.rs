// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde::Serialize;

use super::measurements;
use super::storage_field::{Marker, StorageField};

/// Item measurements that callers can keep after a storage visit.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct StorageFootprint {
    /// Original occupancy converted to micro-SCU when readable and nonnegative.
    pub volume_micro_scu: StorageField<Option<f64>>,
    /// Original positive x, y and z occupancy lengths, excluding UI overrides.
    pub dimensions: StorageField<Option<[f32; 3]>>,
}

impl StorageFootprint {
    /// Uses caller measurements with unknown source markers.
    #[must_use]
    pub fn from_measurements(volume_micro_scu: Option<f64>, dimensions: Option<[f32; 3]>) -> Self {
        Self {
            volume_micro_scu: Marker::UNKNOWN
                .bind(volume_micro_scu.and_then(measurements::usable_volume)),
            dimensions: Marker::UNKNOWN.bind(dimensions.filter(measurements::usable_dimensions)),
        }
    }
}

/// Container measurements for comparing a proposed set against an empty container.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct StorageSpace {
    /// Closed capacity in micro-SCU when readable and nonnegative.
    pub capacity_micro_scu: StorageField<Option<f64>>,
    /// Original positive interior lengths in source axis order.
    pub interior: StorageField<Option<[f32; 3]>>,
    /// Whether the closed policy has a readable, empty excluded-type list.
    pub no_declared_exclusions: StorageField<bool>,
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
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct StorageCheck {
    /// Combined known volume versus the closed capacity.
    pub volume: StorageField<StorageComparison>,
    /// Each item's lengths versus the interior, independently of other items.
    pub dimensions: StorageField<StorageComparison>,
    /// Additional restrictions are present or their absence cannot be established.
    pub unchecked_restrictions: StorageField<bool>,
}

impl StorageCheck {
    /// Reports only arithmetic feasibility under the chosen axes, excluding packing and live state.
    #[must_use]
    pub const fn arithmetic(&self) -> StorageComparison {
        self.arithmetic_field().value()
    }

    /// Includes only the comparisons consulted before the result is determined.
    #[must_use]
    pub const fn arithmetic_field(&self) -> StorageField<StorageComparison> {
        if matches!(self.volume.value(), StorageComparison::Exceeded) {
            return self.volume;
        }
        let marker = self.volume.marker.combine(self.dimensions.marker);
        match (self.volume.value(), self.dimensions.value()) {
            (_, StorageComparison::Exceeded) => marker.bind(StorageComparison::Exceeded),
            (StorageComparison::Within, StorageComparison::Within) => {
                let result = if self.unchecked_restrictions.value() {
                    StorageComparison::Unknown
                } else {
                    StorageComparison::Within
                };
                marker
                    .combine(self.unchecked_restrictions.marker)
                    .bind(result)
            }
            _ => marker.bind(StorageComparison::Unknown),
        }
    }
}

impl StorageSpace {
    /// Uses caller measurements and exclusion coverage with unknown source markers.
    #[must_use]
    pub fn from_measurements(
        capacity_micro_scu: Option<f64>,
        interior: Option<[f32; 3]>,
        no_declared_exclusions: bool,
    ) -> Self {
        Self {
            capacity_micro_scu: Marker::UNKNOWN
                .bind(capacity_micro_scu.and_then(measurements::usable_volume)),
            interior: Marker::UNKNOWN.bind(interior.filter(measurements::usable_dimensions)),
            no_declared_exclusions: Marker::UNKNOWN.bind(no_declared_exclusions),
        }
    }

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
        let mut volume_marker = self.capacity_micro_scu.marker;
        let mut length_marker = match self.interior.marker {
            Marker::Checked(_) => Marker::EMPTY,
            Marker::Unassessed => Marker::Unassessed,
        };
        for item in items {
            volume_marker = volume_marker.combine(item.volume_micro_scu.marker);
            if let Some(value) = item.volume_micro_scu.value() {
                total += value;
            } else {
                known = false;
            }
            length_marker = length_marker
                .combine(item.dimensions.marker)
                .combine(self.interior.marker);
            match (item.dimensions.value(), self.interior.value()) {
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
        let volume = match self.capacity_micro_scu.value() {
            Some(capacity) if total > capacity => StorageComparison::Exceeded,
            Some(_) if known => StorageComparison::Within,
            _ => StorageComparison::Unknown,
        };
        StorageCheck {
            volume: volume_marker.bind(volume),
            dimensions: length_marker.bind(lengths),
            unchecked_restrictions: self
                .no_declared_exclusions
                .marker
                .bind(!self.no_declared_exclusions.value()),
        }
    }
}

#[cfg(test)]
#[path = "equipment_storage_fit_tests.rs"]
mod tests;
