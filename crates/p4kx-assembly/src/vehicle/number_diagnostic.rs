// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use super::{VehicleAttributeEvidence, VehiclePart, VehicleTotalMetric};

/// A diagnostic emitted while interpreting an original vehicle number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum VehicleNumberDiagnostic {
    /// Authored text with no numeric value.
    Unreadable,
    /// A numeric prefix that entered a sum or threshold.
    Partial,
    /// A parsed number that needed its formatting characters removed.
    Cleaned,
}

/// An effective part attribute that reports numeric diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NumberField {
    Mass,
    DamageMax,
    DetachRatio,
}

impl NumberField {
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Mass => "mass",
            Self::DamageMax => "damageMax",
            Self::DetachRatio => "detachRatio",
        }
    }

    pub(super) const fn value(self, part: &VehiclePart) -> Option<f64> {
        match self {
            Self::Mass => part.mass,
            Self::DamageMax => part.damage_max,
            Self::DetachRatio => part.detach_ratio,
        }
    }

    const fn metric(self) -> VehicleTotalMetric {
        match self {
            Self::Mass => VehicleTotalMetric::Mass,
            Self::DamageMax | Self::DetachRatio => VehicleTotalMetric::HullHealth,
        }
    }
}

/// The original input of one emitted vehicle number diagnostic.
#[derive(Debug, Clone, Copy)]
pub struct VehicleNumberUse<'vehicle> {
    kind: VehicleNumberDiagnostic,
    part: &'vehicle VehiclePart,
    field: NumberField,
}

impl<'vehicle> VehicleNumberUse<'vehicle> {
    pub(super) const fn new(
        kind: VehicleNumberDiagnostic,
        part: &'vehicle VehiclePart,
        field: NumberField,
    ) -> Self {
        Self { kind, part, field }
    }

    /// Returns which diagnostic the input produced.
    #[must_use]
    pub const fn kind(self) -> VehicleNumberDiagnostic {
        self.kind
    }

    /// Returns which metric reports the diagnostic.
    #[must_use]
    pub const fn metric(self) -> VehicleTotalMetric {
        self.field.metric()
    }

    /// Borrows the original number attribute and its assignment selectors.
    #[must_use]
    pub fn attribute(self) -> Option<&'vehicle VehicleAttributeEvidence> {
        self.part
            .origins
            .evidence(self.field.name())
            .map(Arc::as_ref)
    }

    /// Borrows the original part name and its assignment selectors.
    #[must_use]
    pub fn part_name(self) -> Option<&'vehicle VehicleAttributeEvidence> {
        self.part.origins.evidence("name").map(Arc::as_ref)
    }
}
