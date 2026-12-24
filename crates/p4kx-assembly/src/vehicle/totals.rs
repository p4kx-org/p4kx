// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

#[path = "totals_accumulate.rs"]
mod accumulate;

#[path = "totals_field_use.rs"]
mod field_use;

pub use field_use::{VehicleTotalFieldPresence, VehicleTotalFieldUse, VehicleTotalMetric};

use super::{ValueOrigin, VehicleImplementation, VehicleNumberUse, VehicleThresholdUse};

/// How many values of a sum came from each [`ValueOrigin`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OriginTally {
    base: usize,
    patch: usize,
    elem: usize,
}

impl OriginTally {
    const fn add(&mut self, origin: ValueOrigin) {
        let slot = match origin {
            ValueOrigin::Base => &mut self.base,
            ValueOrigin::Patch => &mut self.patch,
            ValueOrigin::Elem => &mut self.elem,
        };
        *slot = slot.saturating_add(1);
    }

    /// Returns how many values came from `origin`.
    #[must_use]
    pub const fn count(&self, origin: ValueOrigin) -> usize {
        match origin {
            ValueOrigin::Base => self.base,
            ValueOrigin::Patch => self.patch,
            ValueOrigin::Elem => self.elem,
        }
    }

    /// Returns how many values were counted.
    #[must_use]
    pub const fn total(&self) -> usize {
        self.base
            .saturating_add(self.patch)
            .saturating_add(self.elem)
    }
}

/// A part that destroys or detaches at a share of its hit points.
#[derive(Debug, Clone, PartialEq)]
pub struct PartThreshold {
    part: String,
    health: f64,
    damage: f64,
    origin: ValueOrigin,
}

impl PartThreshold {
    /// Returns the part's name.
    #[must_use]
    pub fn part(&self) -> &str {
        &self.part
    }

    /// Returns the part's `damageMax`.
    #[must_use]
    pub const fn health(&self) -> f64 {
        self.health
    }

    /// Returns the damage at which the part destroys the vehicle or detaches.
    #[must_use]
    pub const fn damage(&self) -> f64 {
        self.damage
    }

    /// Returns where the part's `damageMax` comes from.
    #[must_use]
    pub const fn origin(&self) -> ValueOrigin {
        self.origin
    }
}

/// A number attribute of a part that holds text but no number, with its raw text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadableValue {
    part: String,
    attribute: &'static str,
    raw: String,
}

impl UnreadableValue {
    /// Returns the part's name.
    #[must_use]
    pub fn part(&self) -> &str {
        &self.part
    }

    /// Returns the attribute's name, e.g. `mass`.
    #[must_use]
    pub const fn attribute(&self) -> &'static str {
        self.attribute
    }

    /// Returns the value as stored.
    #[must_use]
    pub fn raw(&self) -> &str {
        &self.raw
    }
}

/// A number attribute of a part of which only a prefix was read, with its raw text, e.g. `12,5x`
/// read as 12. The value enters a sum or a threshold.
#[derive(Debug, Clone, PartialEq)]
pub struct PartialValue {
    part: String,
    attribute: &'static str,
    raw: String,
    read: f64,
}

impl PartialValue {
    /// Returns the part's name.
    #[must_use]
    pub fn part(&self) -> &str {
        &self.part
    }

    /// Returns the attribute's name, e.g. `mass`.
    #[must_use]
    pub const fn attribute(&self) -> &'static str {
        self.attribute
    }

    /// Returns the value as stored.
    #[must_use]
    pub fn raw(&self) -> &str {
        &self.raw
    }

    /// Returns the number that was read from it.
    #[must_use]
    pub const fn read(&self) -> f64 {
        self.read
    }
}

/// Part sums in traversal order, before rounding or physics fallback.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[non_exhaustive]
pub struct VehicleSums {
    /// Total part mass in kilograms.
    pub mass: f64,
    /// Number of parts contributing mass.
    pub mass_parts: usize,
    /// Hit points of structural parts.
    pub health: f64,
    /// Number of parts contributing hit points.
    pub health_parts: usize,
}

impl VehicleSums {
    fn add_mass(&mut self, mass: f64) {
        self.mass += mass;
        self.mass_parts = self.mass_parts.saturating_add(1);
    }
    fn add_health(&mut self, health: f64) {
        self.health += health;
        self.health_parts = self.health_parts.saturating_add(1);
    }
}

/// The sums over the parts of a vehicle implementation: mass, hull hit points and the thresholds
/// at which parts destroy the vehicle or detach (ADR-0061).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VehicleTotals {
    sums: VehicleSums,
    mass_origins: OriginTally,
    health_origins: OriginTally,
    destruction: Vec<PartThreshold>,
    detach: Vec<PartThreshold>,
    unreadable: Vec<UnreadableValue>,
    partial: Vec<PartialValue>,
    cleaned_mass: usize,
    cleaned_damage: usize,
}

impl VehicleTotals {
    /// Returns just the accumulated part sums.
    #[must_use]
    pub const fn sums(&self) -> &VehicleSums {
        &self.sums
    }

    /// Returns the sum of the `mass` of every part, in kilograms.
    #[must_use]
    pub const fn mass(&self) -> f64 {
        self.sums.mass
    }

    /// Returns how many parts state a mass.
    #[must_use]
    pub const fn mass_parts(&self) -> usize {
        self.sums.mass_parts
    }

    /// Returns where the masses summed came from.
    #[must_use]
    pub const fn mass_origins(&self) -> OriginTally {
        self.mass_origins
    }

    /// Returns the sum of the `damageMax` of the structural parts: every part with a positive
    /// `damageMax` except those holding an item port flagged `uneditable` or `invisible`.
    #[must_use]
    pub const fn health(&self) -> f64 {
        self.sums.health
    }

    /// Returns how many parts the health sums.
    #[must_use]
    pub const fn health_parts(&self) -> usize {
        self.sums.health_parts
    }

    /// Returns where the `damageMax` values summed came from.
    #[must_use]
    pub const fn health_origins(&self) -> OriginTally {
        self.health_origins
    }

    /// Returns the parts that destroy the vehicle when they take `damageRatioMin` of their
    /// `damageMax`, in part order.
    #[must_use]
    pub fn destruction(&self) -> &[PartThreshold] {
        &self.destruction
    }

    /// Returns the parts that detach when they take `detachRatio` of their `damageMax` and have
    /// no destroying behaviour, in part order.
    #[must_use]
    pub fn detach(&self) -> &[PartThreshold] {
        &self.detach
    }

    /// Returns the `mass`, `damageMax` and `detachRatio` values that hold text but no number;
    /// they are left out of the sums, never counted as 0.
    #[must_use]
    pub fn unreadable(&self) -> &[UnreadableValue] {
        &self.unreadable
    }

    /// Returns the `mass`, `damageMax` and `detachRatio` values that enter a sum or a threshold
    /// and of which only a numeric prefix was read, because other text than a unit (`d`, `f`,
    /// `kg`) follows it.
    #[must_use]
    pub fn partial(&self) -> &[PartialValue] {
        &self.partial
    }

    /// Returns how many numbers read carried invisible format characters that were dropped.
    #[must_use]
    pub const fn cleaned(&self) -> usize {
        self.cleaned_mass.saturating_add(self.cleaned_damage)
    }

    /// Returns how many `mass` numbers needed their format characters dropped.
    #[must_use]
    pub const fn cleaned_mass(&self) -> usize {
        self.cleaned_mass
    }

    /// Returns how many `damageMax` and `detachRatio` numbers needed their format characters
    /// dropped.
    #[must_use]
    pub const fn cleaned_damage(&self) -> usize {
        self.cleaned_damage
    }
}

impl VehicleImplementation {
    /// Sums part mass and hull health without retaining thresholds or diagnostics.
    #[must_use]
    pub fn part_sums(&self) -> VehicleSums {
        let mut sums = VehicleSums::default();
        for part in self.iter() {
            accumulate::part_sums(&mut sums, part);
        }
        sums
    }

    /// Returns the sums over the parts: mass, hull hit points and the destruction and detach
    /// thresholds.
    #[must_use]
    pub fn totals(&self) -> VehicleTotals {
        self.totals_with_field_uses(|_| {})
    }

    /// Returns the same totals while visiting the mass and hull fields of retained parts.
    ///
    /// Field use evidence covers the consulted fields. Aggregate membership and file selection
    /// require their own evidence.
    #[must_use]
    pub fn totals_with_field_uses<'vehicle>(
        &'vehicle self,
        observe: impl FnMut(VehicleTotalFieldUse<'vehicle>),
    ) -> VehicleTotals {
        self.totals_with_threshold_uses(observe, |_| {})
    }

    /// Returns vehicle totals and visits each admitted threshold at its output ordinal.
    #[must_use]
    pub fn totals_with_threshold_uses<'vehicle>(
        &'vehicle self,
        observe: impl FnMut(VehicleTotalFieldUse<'vehicle>),
        threshold: impl FnMut(VehicleThresholdUse<'vehicle>),
    ) -> VehicleTotals {
        self.totals_with_diagnostic_uses(observe, threshold, |_| {})
    }

    /// Returns vehicle totals and visits the original fields of emitted number diagnostics.
    #[must_use]
    pub fn totals_with_diagnostic_uses<'vehicle>(
        &'vehicle self,
        mut observe: impl FnMut(VehicleTotalFieldUse<'vehicle>),
        mut threshold: impl FnMut(VehicleThresholdUse<'vehicle>),
        mut diagnostic: impl FnMut(VehicleNumberUse<'vehicle>),
    ) -> VehicleTotals {
        let mut totals = VehicleTotals::default();
        for (index, part) in self.iter().enumerate() {
            let behavior = self
                .declarations
                .threshold_behaviors
                .get(index)
                .and_then(Option::as_ref);
            accumulate::mass(&mut totals, part, &mut observe, &mut diagnostic);
            accumulate::hull(
                &mut totals,
                part,
                &mut observe,
                &mut diagnostic,
                |kind, ordinal| {
                    threshold(VehicleThresholdUse::new(kind, ordinal, part, behavior));
                },
            );
        }
        totals
    }
}
