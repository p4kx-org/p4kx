// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::path::Path;

use p4kx_extraction::CancelToken;

use super::ReducedError;
use super::cargo_grids::CargoGrids;
use super::cargo_placements;
use super::completeness;
use super::selected_texts::{PortLabels, SelectedTexts};
use super::ship_cargo::{self, ShipCargo};
use super::ship_loadout::ReducedLoadout;
use crate::catalog_queries::ParsedCatalogQueries;
use crate::catalog_rows::staged::{StagedCatalogRows, StagedCatalogSequence, StagedCatalogTable};
use crate::contract_loadout::{EntityKind, Loadout};
use crate::default_mount_editability::DefaultMountIndex;
use crate::loadout::Wanted;

pub(super) const LOADOUTS: &str = "loadouts";

pub(super) struct ShipEquipment {
    pub(super) loadouts: StagedCatalogSequence,
    pub(super) cargo_grids: StagedCatalogTable,
    pub(super) cargo_placements: StagedCatalogTable,
    pub(super) ship_base_facts: StagedCatalogTable,
}

fn verified_loadout<'read>(
    root: &Wanted,
    row: Option<&'read Loadout>,
) -> Result<Option<&'read Loadout>, ReducedError> {
    match row {
        None if root.kind == EntityKind::Item => Ok(None),
        Some(loadout)
            if loadout.record_index() == root.record_index
                && loadout.entity_guid() == root.guid.get()
                && loadout.entity_kind() == root.kind =>
        {
            Ok(Some(loadout))
        }
        _ => Err(ReducedError::IncompleteScope(LOADOUTS)),
    }
}

pub(super) fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
    mut cargo: BTreeMap<u32, ShipCargo>,
    texts: &mut SelectedTexts,
) -> Result<(ShipEquipment, DefaultMountIndex), ReducedError> {
    let (grids, cargo_grids) = CargoGrids::collect(parsed, scratch, cancel)?;
    let mut loadouts = StagedCatalogRows::new(scratch, cancel);
    let mut labels = PortLabels::default();
    let mut mounts = DefaultMountIndex::reduced();
    let mut placements = StagedCatalogRows::new(scratch, cancel);
    let mut facts = StagedCatalogRows::new(scratch, cancel);
    let mut placement_count = 0;
    let ship_count = cargo.len();
    let summary = parsed.visit_reduced_loadouts(
        cancel,
        |record| Ok(grids.links(record)),
        |owner| {
            let root = owner.root;
            let Some(loadout) = verified_loadout(&root, owner.row)? else {
                return Ok(());
            };
            loadouts.append(&ReducedLoadout::from(loadout))?;
            labels.observe(loadout.ports());
            if root.kind == EntityKind::Item {
                return Ok(());
            }
            let base = cargo
                .remove(&root.record_index)
                .ok_or(ReducedError::IncompleteScope(ship_cargo::PATH))?;
            if base.ship_record_index.value != Some(root.record_index)
                || base.ship_guid.value != Some(root.guid)
            {
                return Err(ReducedError::IncompleteScope(ship_cargo::PATH));
            }
            let installed =
                cargo_placements::stage(loadout, owner.placements, &grids, &mut placements)?;
            placement_count += installed.len();
            mounts.observe(loadout)?;
            facts.append(&base.row(&installed)?)?;
            Ok(())
        },
    )?;
    completeness::all_fields(LOADOUTS, summary.availability, &summary.coverage)?;
    if !summary.dependencies_complete || !cargo.is_empty() {
        return Err(ReducedError::IncompleteScope(LOADOUTS));
    }
    let loadouts = loadouts.finish_sequence()?;
    completeness::rows(LOADOUTS, summary.row_count, loadouts.len())?;
    labels.publish(parsed, texts, cancel)?;
    let placements = placements.finish(grids.placement_availability(placement_count))?;
    completeness::rows(cargo_placements::PATH, placement_count, placements.len())?;
    let facts = facts.finish(summary.availability)?;
    completeness::rows(ship_cargo::PATH, ship_count, facts.len())?;
    Ok((
        ShipEquipment {
            loadouts,
            cargo_grids,
            cargo_placements: placements,
            ship_base_facts: facts,
        },
        mounts,
    ))
}
