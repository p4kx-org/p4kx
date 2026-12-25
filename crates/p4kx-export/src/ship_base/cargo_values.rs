// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use p4kx_assembly::{EntityNode, LoadoutEntry};
use p4kx_extraction::{CancelToken, Guid, SourceValue, SourcedValue, TreeBuilder};

use super::{CargoAdmission, ContainerInput, installed_scu};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_query_session::checkpoint;
use crate::catalog_read::original::OriginalFlowFields;
use crate::catalog_v3::resource_network_placements::LoadoutPosition;
use crate::ship_base::{CargoPurpose, CargoTotals, mining_flag};
use crate::{CatalogError, ExportAccountingError};

/// Measured capacities without an assessment of unresolved ports or dependencies.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct ShipCargoValues {
    /// Known installed SCU, including dedicated storage.
    pub installed_scu: Option<f64>,
    /// Ordinary freight eligible for automatic loading by storage role.
    pub freight_scu: Option<f64>,
    /// Dedicated workbench and fabricator storage.
    pub crafting_scu: Option<f64>,
    /// Dedicated mining storage.
    pub mining_scu: Option<f64>,
    /// Reached grids whose capacity could not be calculated.
    pub grids_with_issue: usize,
    /// A resolver reported an unread or undecided Loadout branch.
    pub has_unresolved_loadout: bool,
}

/// One reached cargo grid and its physical position in the default Loadout.
#[derive(Debug)]
#[non_exhaustive]
pub struct ShipCargoMountValue {
    /// Display path, which need not be unique.
    pub port_path: String,
    /// Physical port ordinals relative to the selected Ship.
    pub position: LoadoutPosition,
    /// Attached grid GUID.
    pub target_guid: Guid,
    /// Physical grid Record when available.
    pub target_record_index: Option<u32>,
    /// Referenced storage container.
    pub storage: Option<Guid>,
    /// Resolved inventory container Record.
    pub inventory_record_index: Option<u32>,
    /// Calculated capacity in SCU.
    pub capacity_scu: Option<f64>,
    /// Known storage role.
    pub purpose: Option<CargoPurpose>,
}

#[derive(Default)]
pub(crate) struct GridValues<'source> {
    trees: TreeBuilder<'source>,
    containers: HashMap<Guid, Storage>,
    flags: HashMap<u32, SourcedValue<bool>>,
}

#[derive(Default)]
struct Storage {
    record_index: Option<u32>,
    amount: Option<f64>,
    ordinary: Option<SourcedValue<bool>>,
}

impl<'source> GridValues<'source> {
    pub(crate) fn read(
        &mut self,
        root: &EntityNode,
        input: &OriginalCatalogInput<'source, 'source>,
        cancel: Option<&CancelToken>,
        mut mounts: Option<&mut Vec<ShipCargoMountValue>>,
    ) -> Result<ShipCargoValues, CatalogError> {
        let entries = if mounts.is_some() {
            root.loadout_with_port_positions()
        } else {
            root.loadout()
        };
        let mut totals = CargoTotals::default();
        let mut grids = 0;
        let mut issues = 0;
        let mut sum = 0.0;
        for entry in &entries {
            checkpoint(cancel)?;
            let Some(node) = entry.entity() else { continue };
            if !matches!(CargoAdmission::of(node), CargoAdmission::Grid) {
                continue;
            }
            grids += 1;
            let (amount, purpose) = self.grid(node, input, cancel)?;
            if let Some(rows) = &mut mounts {
                rows.push(self.mount(root, entry, node, amount, &purpose)?);
            }
            if let Some(amount) = amount {
                sum += amount;
                if let SourceValue::Present(purpose) = purpose {
                    totals.add(purpose, amount);
                    continue;
                }
            } else {
                issues += 1;
            }
            totals.invalidate();
        }
        let (has_unresolved_loadout, unresolved_cargo) =
            super::cargo_observed::unresolved_ports(root, &entries);
        if grids == 0 && unresolved_cargo {
            totals.invalidate();
        }
        Ok(ShipCargoValues {
            installed_scu: installed_scu(grids, issues, sum),
            freight_scu: totals.amount(CargoPurpose::Freight),
            crafting_scu: totals.amount(CargoPurpose::Crafting),
            mining_scu: totals.amount(CargoPurpose::Mining),
            grids_with_issue: issues,
            has_unresolved_loadout,
        })
    }

    fn mount(
        &self,
        root: &EntityNode,
        entry: &LoadoutEntry<'_>,
        node: &EntityNode,
        capacity_scu: Option<f64>,
        purpose: &SourceValue<CargoPurpose>,
    ) -> Result<ShipCargoMountValue, CatalogError> {
        let index = root
            .record_index()
            .ok_or(ExportAccountingError::UnobservedFailure)?;
        let ordinals = entry
            .port_ordinals()
            .ok_or(ExportAccountingError::UnobservedFailure)?;
        let storage = node.inventory_container();
        Ok(ShipCargoMountValue {
            port_path: entry.path().to_owned(),
            position: LoadoutPosition::from_port_ordinals(index, ordinals)?,
            target_guid: node.guid(),
            target_record_index: node.record_index(),
            storage,
            inventory_record_index: storage.and_then(|id| self.containers.get(&id)?.record_index),
            capacity_scu,
            purpose: match purpose {
                SourceValue::Present(value) => Some(*value),
                _ => None,
            },
        })
    }

    fn grid(
        &mut self,
        node: &EntityNode,
        input: &OriginalCatalogInput<'source, 'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<(Option<f64>, SourceValue<CargoPurpose>), CatalogError> {
        let Some(guid) = node.inventory_container() else {
            return Ok((None, SourceValue::Unreadable));
        };
        let storage = match self.containers.entry(guid) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(storage(input, guid, &mut self.trees, cancel)?),
        };
        let Some(policy) = &storage.ordinary else {
            return Ok((storage.amount, SourceValue::Unreadable));
        };
        let index = node
            .record_index()
            .ok_or(ExportAccountingError::UnobservedFailure)?;
        let flag = match self.flags.entry(index) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let record = input
                    .forge()
                    .record(index)
                    .ok_or(ExportAccountingError::UnobservedFailure)?;
                let tree = self.trees.build(&record).map_err(CatalogError::DataForge)?;
                let scope = input.record_scope(&record, &tree)?;
                entry.insert(mining_flag(&OriginalFlowFields::read(&scope, cancel)?)?)
            }
        };
        Ok((
            storage.amount,
            CargoPurpose::from_storage(node.class_name(), flag, policy),
        ))
    }
}

fn storage<'source>(
    input: &OriginalCatalogInput<'source, 'source>,
    guid: Guid,
    trees: &mut TreeBuilder<'source>,
    cancel: Option<&CancelToken>,
) -> Result<Storage, CatalogError> {
    let Some(record) = input.forge().record_by_guid(guid) else {
        return Ok(Storage::default());
    };
    let Ok(tree) = trees.build(&record) else {
        return Ok(Storage {
            record_index: Some(record.index()),
            ..Storage::default()
        });
    };
    let amount = ContainerInput::select(tree.root(), &mut |_, _, _, _| {})
        .measure()
        .scu();
    let scope = input.record_scope(&record, &tree)?;
    let fields = OriginalFlowFields::read(&scope, cancel)?;
    let ordinary =
        super::cargo_capacity_origin::ordinary_policy(input, &record, &tree, &fields, |_| Ok(()))?;
    Ok(Storage {
        record_index: Some(record.index()),
        amount,
        ordinary,
    })
}
