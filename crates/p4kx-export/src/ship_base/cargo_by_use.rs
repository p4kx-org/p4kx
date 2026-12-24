// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{FieldOrigin, SourceUses, SourceValue, SourceValueState, SourcedValue};
use schemars::JsonSchema;
use serde::Serialize;

use super::ShipCargoMountSource;
use crate::CatalogError;
use crate::catalog_v3::cargo_source;
use crate::schema_fields::every_field_required;

/// Storage role of one installed cargo grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(extend("x-p4kx-vocabularyClass" = "control"))]
#[non_exhaustive]
pub enum CargoPurpose {
    /// Ordinary freight, eligible for automatic loading by storage role.
    Freight,
    /// Dedicated storage for a workbench or fabricator.
    Crafting,
    /// Dedicated mining storage.
    Mining,
}

impl CargoPurpose {
    /// Returns whether the role permits autoload, independently of terminal availability.
    #[must_use]
    pub const fn auto_load_eligible(self) -> bool {
        matches!(self, Self::Freight)
    }

    pub(super) fn from_storage(
        class: &str,
        flag: &SourcedValue<bool>,
        ordinary: &SourcedValue<bool>,
    ) -> SourceValue<Self> {
        let mining = if flag.state() == SourceValueState::Absent {
            (ordinary.value() == Some(&true)).then_some(false)
        } else {
            flag.value().copied()
        };
        Self::classify(class, mining)
    }

    pub(super) fn classify(class: &str, mining: Option<bool>) -> SourceValue<Self> {
        let crafting = class.split('_').any(|token| {
            [
                "FPSCraftingBench",
                "CraftingBench",
                "Workbench",
                "ItemFabricator",
                "Fabricator",
            ]
            .iter()
            .any(|role| token.eq_ignore_ascii_case(role))
        });
        match (crafting, mining) {
            (true, Some(true)) => SourceValue::Invalid,
            (true, Some(false)) => SourceValue::Present(Self::Crafting),
            (false, Some(true)) => SourceValue::Present(Self::Mining),
            (false, Some(false)) => SourceValue::Present(Self::Freight),
            (_, None) => SourceValue::Unreadable,
        }
    }
}

/// Disjoint installed capacities in SCU. Only freight is eligible for automatic loading.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct CargoByUse {
    complete: bool,
    freight_scu: SourcedValue<f64>,
    crafting_scu: SourcedValue<f64>,
    mining_scu: SourcedValue<f64>,
}

// Only finite amounts are admitted by the private constructor.
impl Eq for CargoByUse {}

impl CargoByUse {
    /// Returns whether the split covers all cargo ports and known roles.
    #[must_use]
    pub const fn is_complete(&self) -> bool {
        self.complete
    }

    /// Borrows ordinary freight capacity, excluding crafting and mining storage.
    #[must_use]
    pub const fn freight_scu(&self) -> &SourcedValue<f64> {
        &self.freight_scu
    }

    /// Borrows dedicated workbench and fabricator capacity.
    #[must_use]
    pub const fn crafting_scu(&self) -> &SourcedValue<f64> {
        &self.crafting_scu
    }

    /// Borrows capacity reserved for mining.
    #[must_use]
    pub const fn mining_scu(&self) -> &SourcedValue<f64> {
        &self.mining_scu
    }

    pub(super) const fn origins(&self) -> [&FieldOrigin; 3] {
        [
            self.freight_scu.origin(),
            self.crafting_scu.origin(),
            self.mining_scu.origin(),
        ]
    }

    pub(super) fn collect(
        uses: &SourceUses,
        installed: &SourcedValue<f64>,
        complete: bool,
        mounts: &[ShipCargoMountSource],
    ) -> Result<Self, CatalogError> {
        let mut totals = CargoTotals::default();
        for mount in mounts {
            if let (Some(purpose), Some(amount)) =
                (mount.purpose().value(), mount.capacity_scu().value())
            {
                totals.add(*purpose, *amount);
            } else {
                totals.invalidate();
            }
        }
        let origins = std::iter::once(installed.origin())
            .chain(mounts.iter().map(|mount| mount.purpose().origin()));
        let origin = uses.origin_with_origins(origins, true)?;
        let amount = |purpose| {
            let state = totals
                .amount(purpose)
                .filter(|_| complete || !mounts.is_empty())
                .map_or(SourceValue::Unreadable, SourceValue::Present);
            uses.value_with_origins(state, &[&origin])
        };
        Ok(Self {
            complete: complete && totals.is_complete(),
            freight_scu: amount(CargoPurpose::Freight)?,
            crafting_scu: amount(CargoPurpose::Crafting)?,
            mining_scu: amount(CargoPurpose::Mining)?,
        })
    }
}

#[derive(Default)]
pub(crate) struct CargoTotals {
    freight: f64,
    crafting: f64,
    mining: f64,
    incomplete: bool,
}

impl CargoTotals {
    pub(crate) fn add(&mut self, purpose: CargoPurpose, amount: f64) {
        if !cargo_source::is_valid_closed_capacity(amount) {
            self.invalidate();
            return;
        }
        match purpose {
            CargoPurpose::Freight => self.freight += amount,
            CargoPurpose::Crafting => self.crafting += amount,
            CargoPurpose::Mining => self.mining += amount,
        }
    }

    pub(crate) const fn invalidate(&mut self) {
        self.incomplete = true;
    }

    fn is_complete(&self) -> bool {
        !self.incomplete
            && [self.freight, self.crafting, self.mining]
                .into_iter()
                .all(|value| {
                    cargo_source::is_valid_closed_capacity(cargo_source::round_capacity(value))
                })
    }

    pub(crate) fn amount(&self, purpose: CargoPurpose) -> Option<f64> {
        let amount = cargo_source::round_capacity(match purpose {
            CargoPurpose::Freight => self.freight,
            CargoPurpose::Crafting => self.crafting,
            CargoPurpose::Mining => self.mining,
        });
        (!self.incomplete && cargo_source::is_valid_closed_capacity(amount)).then_some(amount)
    }
}

#[cfg(test)]
mod tests {
    use super::{CargoPurpose, CargoTotals, cargo_source};

    #[test]
    fn totals_sum_published_mount_precision_and_reject_overflow() {
        let mut totals = CargoTotals::default();
        for _ in 0..2 {
            totals.add(
                CargoPurpose::Crafting,
                cargo_source::round_capacity(0.00006),
            );
        }
        assert_eq!(totals.amount(CargoPurpose::Crafting), Some(0.0002));
        totals.add(CargoPurpose::Mining, f64::MAX);
        assert_eq!(totals.amount(CargoPurpose::Mining), None);
        assert!(!totals.is_complete());
    }
}
