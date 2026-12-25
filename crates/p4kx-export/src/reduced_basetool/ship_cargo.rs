// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::ReducedError;
use super::cargo_grids::GridFacts;
use super::cargo_placements::InstalledGrid;
use super::cell::{self, Cell};
use crate::catalog_queries::equipment::{CapacityStatus, ShipBaseFacts, ShipCargoMountSource};
use crate::catalog_v3::cargo_source;
use crate::catalog_v3::resource_network_placements::LoadoutPosition;
use crate::guid_text::CatalogGuid;
use crate::ship_base::{CargoPurpose, CargoTotals};

pub(super) const PATH: &str = "projections.shipBaseFacts";

pub(super) struct ShipCargo {
    pub(super) ship_guid: Cell<CatalogGuid>,
    pub(super) ship_record_index: Cell<u32>,
    canonical: CanonicalCargo,
}

impl From<&ShipBaseFacts> for ShipCargo {
    fn from(facts: &ShipBaseFacts) -> Self {
        let cargo = facts.cargo();
        Self {
            ship_guid: Cell::from(&facts.ship_guid()).map(|guid| CatalogGuid(*guid)),
            ship_record_index: Cell::from(facts.ship_record_index()).map(|value| *value),
            canonical: CanonicalCargo {
                scu: Cell::from(cargo.scu()).map(|value| *value),
                scu_complete: cargo.scu_complete(),
                grids_with_issue: Cell::from(cargo.grids_with_issue()).map(|value| *value),
                unresolved_loadout: cargo.has_unresolved_loadout(),
                mounts: cargo.mounts().iter().map(Mount::from).collect(),
            },
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CanonicalCargo {
    scu: Cell<f64>,
    scu_complete: bool,
    grids_with_issue: Cell<u64>,
    unresolved_loadout: bool,
    mounts: Vec<Mount>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Mount {
    position: Cell<LoadoutPosition>,
    capacity_scu: Cell<f64>,
    purpose: Cell<CargoPurpose>,
    #[serde(skip)]
    attachment_index: Option<u32>,
    #[serde(skip)]
    attachment_guid: Option<CatalogGuid>,
    #[serde(skip)]
    inventory_index: Option<u32>,
}

impl From<&ShipCargoMountSource> for Mount {
    fn from(mount: &ShipCargoMountSource) -> Self {
        let attachment = mount.attachment();
        Self {
            position: Cell::from(mount.position()).map(Clone::clone),
            capacity_scu: Cell::from(mount.capacity_scu()).map(|value| *value),
            purpose: Cell::from(mount.purpose()).map(|value| *value),
            attachment_index: attachment.target_record_index().value().copied(),
            attachment_guid: attachment.target_guid().value().copied(),
            inventory_index: mount.inventory_record_index().value().copied(),
        }
    }
}

impl ShipCargo {
    pub(super) fn row<'source>(
        &'source self,
        installed: &BTreeMap<&[u32], Option<InstalledGrid<'_>>>,
    ) -> Result<impl Serialize + 'source, ReducedError> {
        let record = self
            .ship_record_index
            .value
            .ok_or(ReducedError::IncompleteScope(PATH))?;
        Ok(Row {
            ship_guid: &self.ship_guid,
            ship_record_index: &self.ship_record_index,
            cargo: Cargo {
                canonical: &self.canonical,
                by_use: Volumes::calculate(record, &self.canonical, installed)?,
            },
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Row<'source> {
    ship_guid: &'source Cell<CatalogGuid>,
    ship_record_index: &'source Cell<u32>,
    cargo: Cargo<'source>,
}

#[derive(Serialize)]
struct Cargo<'source> {
    #[serde(flatten)]
    canonical: &'source CanonicalCargo,
    #[serde(flatten)]
    by_use: Volumes,
}

#[derive(Serialize)]
struct Volumes {
    freight: Volume,
    crafting: Volume,
    mining: Volume,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Volume {
    auto_load_eligible: bool,
    observed_scu: Option<f64>,
    scu: Option<f64>,
    complete: bool,
    contains_encrypted_source: Option<bool>,
}

impl Volume {
    fn new(
        purpose: CargoPurpose,
        observed_scu: Option<f64>,
        complete: bool,
        encrypted: Option<bool>,
    ) -> Self {
        let scu = observed_scu.filter(|_| complete);
        Self {
            auto_load_eligible: purpose.auto_load_eligible(),
            observed_scu,
            scu,
            complete: scu.is_some(),
            contains_encrypted_source: if scu.is_some() || encrypted == Some(true) {
                encrypted
            } else {
                None
            },
        }
    }
}

impl Volumes {
    fn calculate(
        record: u32,
        original: &CanonicalCargo,
        installed: &BTreeMap<&[u32], Option<InstalledGrid<'_>>>,
    ) -> Result<Self, ReducedError> {
        let mut complete = original.scu_complete;
        let mut encrypted = cell::merge_encryption(
            original.scu.contains_encrypted_source,
            original.grids_with_issue.contains_encrypted_source,
        );
        let mut totals = CargoTotals::default();
        let mut positions = BTreeSet::new();
        for mount in &original.mounts {
            encrypted = cell::merge_encryption(encrypted, mount.purpose.contains_encrypted_source);
            encrypted = cell::merge_encryption(encrypted, mount.position.contains_encrypted_source);
            encrypted =
                cell::merge_encryption(encrypted, mount.capacity_scu.contains_encrypted_source);
            let Some(position) = mount.position.value.as_ref() else {
                totals.invalidate();
                complete = false;
                continue;
            };
            if position.loadout_record_index() != record
                || !positions.insert(position.port_ordinals())
            {
                return Err(ReducedError::IncompleteScope(PATH));
            }
            let amount = match installed.get(position.port_ordinals()) {
                Some(Some(link)) => {
                    encrypted = cell::merge_encryption(encrypted, link.placement_encrypted);
                    encrypted = cell::merge_encryption(
                        encrypted,
                        link.grid.mining_only.contains_encrypted_source,
                    );
                    if let Some(capacity) = &link.grid.capacity {
                        encrypted = cell::merge_encryption(
                            encrypted,
                            capacity.scu.contains_encrypted_source,
                        );
                    }
                    mount.amount(link.grid)
                }
                Some(None) => None,
                None => mount.unplaced_crafting(),
            };
            let Some((amount, purpose)) = amount else {
                totals.invalidate();
                complete = false;
                continue;
            };
            totals.add(purpose, amount);
        }
        let volume = |purpose| {
            let observed = totals
                .amount(purpose)
                .filter(|_| complete || !original.mounts.is_empty());
            Volume::new(purpose, observed, complete, encrypted)
        };
        Ok(Self {
            freight: volume(CargoPurpose::Freight),
            crafting: volume(CargoPurpose::Crafting),
            mining: volume(CargoPurpose::Mining),
        })
    }
}

impl Mount {
    fn unplaced_crafting(&self) -> Option<(f64, CargoPurpose)> {
        let CargoPurpose::Crafting = self.purpose.value? else {
            return None;
        };
        self.attachment_index?;
        self.attachment_guid?;
        self.inventory_index?;
        Some((self.capacity_scu.value?, CargoPurpose::Crafting))
    }

    fn amount(&self, grid: &GridFacts) -> Option<(f64, CargoPurpose)> {
        let capacity = grid.capacity.as_ref()?;
        let amount = self.capacity_scu.value?;
        let purpose = self.purpose.value?;
        let mining = grid.mining_only.value?;
        (self.attachment_index == Some(grid.key.record)
            && self.attachment_guid == Some(grid.key.guid)
            && self.inventory_index.is_some()
            && self.inventory_index == capacity.inventory_record_index
            && matches!(capacity.status, CapacityStatus::Available)
            && capacity.scu.value.map(f64::to_bits) == Some(amount.to_bits())
            && mining == (purpose == CargoPurpose::Mining)
            && cargo_source::is_valid_closed_capacity(amount))
        .then_some((amount, purpose))
    }
}

#[cfg(test)]
#[path = "ship_cargo_live_tests.rs"]
mod live_tests;

#[cfg(test)]
#[path = "freight_tests.rs"]
mod tests;
