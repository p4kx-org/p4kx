// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::path::Path;

use p4kx_assembly::PaintTagIndex;
use p4kx_extraction::{Archive, CancelToken, Language};
use serde::Serialize;

use super::ReducedError;
use super::completeness;
use super::declared_equipment::{self, Declarations, EquipmentTargets};
use super::item::Item;
use super::item_definitions;
use super::manufacturer_definitions;
use super::record_targets::RecordTargets;
use super::selected_texts::{SelectedTexts, TextRefs};
use super::ship::Ship;
use super::ship_cargo::ShipCargo;
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::ParsedCatalogQueries;
use crate::catalog_queries::equipment::paints::read_observed_fleet;
use crate::catalog_query_session::checkpoint;
use crate::catalog_rows::staged::{StagedCatalogRows, StagedCatalogSequence, StagedCatalogTable};
use crate::catalog_v3::tag_catalog;
use crate::contract_entities::Paint;
use crate::paint::{PaintCandidate, ShipPaintMatches};
use crate::ship::ShipIdentity;
use crate::ship_store_pledge::{ShipStorePledges, ship_store_pledges};
use crate::ship_store_slugs::StoreSlugs;
use crate::source_value_catalog::SourceRecordReference;

#[cfg(test)]
#[path = "paint_fleet_tests.rs"]
mod paint_fleet_tests;

#[cfg(test)]
#[path = "paint_installed_witness.rs"]
mod paint_installed_witness;

pub(super) const ITEMS: &str = "items";
pub(super) const SHIPS: &str = "ships";
pub(super) const PAINTS: &str = "paints";
pub(super) const STORE_SLUGS: &str = "shipStoreSlugs";

pub(super) struct Entities {
    pub(super) items: StagedCatalogSequence,
    pub(super) item_definitions: StagedCatalogTable,
    pub(super) item_targets: RecordTargets,
    pub(super) equipment: Declarations,
    pub(super) ships: StagedCatalogSequence,
    pub(super) paints: StagedCatalogSequence,
    pub(super) ship_store_slugs: StagedCatalogSequence,
    pub(super) ship_store_pledges: ShipStorePledges,
    pub(super) manufacturers: StagedCatalogTable,
    pub(super) ship_cargo: BTreeMap<u32, ShipCargo>,
}

pub(super) fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
    texts: &mut SelectedTexts,
) -> Result<Entities, ReducedError> {
    if ![Language::English, Language::German]
        .into_iter()
        .all(|language| parsed.languages().contains(&language))
        || parsed.languages().len() != 2
    {
        return Err(ReducedError::IncompleteScope("texts"));
    }
    let (manufacturers, manufacturer_targets) =
        manufacturer_definitions::collect(parsed, scratch, cancel, texts)?;
    let ships = collect_ships(parsed, scratch, cancel, texts, &manufacturer_targets)?;
    let (items, paints) = collect_items(parsed, scratch, cancel, &ships.targets)?;
    let item_definitions =
        item_definitions::collect(parsed, scratch, cancel, texts, &manufacturer_targets)?;
    let equipment = declared_equipment::collect(
        parsed,
        scratch,
        cancel,
        &EquipmentTargets {
            ships: &ships.targets,
            items: &item_definitions.targets,
        },
        texts,
    )?;
    Ok(Entities {
        items,
        item_definitions: item_definitions.table,
        item_targets: item_definitions.targets,
        equipment,
        ships: ships.rows,
        paints,
        ship_store_slugs: ships.store_slugs,
        ship_store_pledges: ship_store_pledges()?,
        manufacturers,
        ship_cargo: ships.cargo,
    })
}

struct StagedShips {
    rows: StagedCatalogSequence,
    store_slugs: StagedCatalogSequence,
    targets: RecordTargets,
    cargo: BTreeMap<u32, ShipCargo>,
}

fn collect_ships(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
    texts: &mut SelectedTexts,
    manufacturer_targets: &RecordTargets,
) -> Result<StagedShips, ReducedError> {
    let mapping = StoreSlugs::embedded()?;
    parsed.with_reduced_ships(cancel, |snapshot| {
        let sources = snapshot.sources();
        completeness::all_fields(SHIPS, sources.availability(), sources.coverage())?;
        if !sources.dependency_coverage().is_complete() {
            return Err(ReducedError::IncompleteScope(SHIPS));
        }
        let mut targets = RecordTargets::default();
        for row in snapshot.rows() {
            checkpoint(cancel)?;
            targets.insert(SHIPS, row.source())?;
        }
        let mut staged = StagedCatalogRows::new(scratch, cancel);
        let mut references = TextRefs::default();
        let mut identities = Vec::new();
        let mut cargo = BTreeMap::new();
        for row in snapshot.rows() {
            targets.verify_variant(
                SHIPS,
                row.variant_of()
                    .and_then(p4kx_extraction::SourcedValue::value),
            )?;
            staged.append(&Ship::project(row, &mut references, |reference| {
                verify_manufacturer(reference, manufacturer_targets)
            })?)?;
            identities.push(ShipIdentity::read(row.source())?);
            let base = ShipCargo::from(row.base_facts());
            let index = base
                .ship_record_index
                .value
                .ok_or(ReducedError::IncompleteScope(SHIPS))?;
            if cargo.insert(index, base).is_some() {
                return Err(ReducedError::IncompleteScope(SHIPS));
            }
        }
        texts.add(
            references,
            sources.public_names(),
            sources.game_texts(),
            cancel,
        )?;
        let ships = staged.finish_sequence()?;
        completeness::rows(SHIPS, snapshot.rows().len(), ships.len())?;
        let slugs = collect_store_slugs(&mapping, &identities, scratch, cancel)?;
        Ok(StagedShips {
            rows: ships,
            store_slugs: slugs,
            targets,
            cargo,
        })
    })?
}

fn collect_store_slugs(
    mapping: &StoreSlugs,
    ships: &[ShipIdentity<'_>],
    scratch: &Path,
    cancel: Option<&CancelToken>,
) -> Result<StagedCatalogSequence, ReducedError> {
    let resolved = mapping.resolve(
        ships.iter().map(|ship| (ship.guid.get(), ship.class_name)),
        false,
    );
    let mut staged = StagedCatalogRows::new(scratch, cancel);
    for row in &resolved.exported {
        staged.append(row)?;
    }
    let rows = staged.finish_sequence()?;
    completeness::rows(STORE_SLUGS, resolved.exported.len(), rows.len())?;
    Ok(rows)
}

fn verify_manufacturer(
    reference: &SourceRecordReference<'_>,
    targets: &RecordTargets,
) -> Result<(), ReducedError> {
    if let Some(index) = reference.resolved_index() {
        let guid = reference
            .guid()
            .value()
            .copied()
            .ok_or(ReducedError::IncompleteScope(SHIPS))?;
        targets.verify(manufacturer_definitions::PATH, index, guid)?;
    }
    Ok(())
}

fn collect_items(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
    ship_targets: &RecordTargets,
) -> Result<(StagedCatalogSequence, StagedCatalogSequence), ReducedError> {
    parsed.with_reduced_items(cancel, |archive, input, items| {
        completeness::all_fields(ITEMS, items.availability, &items.coverage)?;
        let mut targets = RecordTargets::default();
        for item in &items.rows {
            checkpoint(cancel)?;
            targets.insert(ITEMS, item.source().source())?;
        }
        let mut staged = StagedCatalogRows::new(scratch, cancel);
        let mut candidates = Vec::new();
        for item in &items.rows {
            targets.verify_variant(ITEMS, item.variant_of().value())?;
            staged.append(&Item::from(item))?;
            if !item.paint.source_set_complete {
                return Err(ReducedError::IncompleteScope(PAINTS));
            }
            if crate::paint::is_paint(item) {
                candidates.push(PaintCandidate::read(item)?);
            }
        }
        let staged_items = staged.finish_sequence()?;
        completeness::rows(ITEMS, items.rows.len(), staged_items.len())?;
        let paints = collect_paints(archive, input, &candidates, scratch, cancel, ship_targets)?;
        Ok((staged_items, paints))
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PaintRow<'source> {
    #[serde(flatten)]
    compatibility: &'source Paint,
    item_record_index: u32,
    ship_record_indices: Vec<u32>,
}

fn collect_paints<'source>(
    archive: &'source Archive,
    input: &'source OriginalCatalogInput<'source, 'source>,
    candidates: &[PaintCandidate<'_, '_>],
    scratch: &Path,
    cancel: Option<&CancelToken>,
    ships: &RecordTargets,
) -> Result<StagedCatalogSequence, ReducedError> {
    let mut staged = StagedCatalogRows::new(scratch, cancel);
    if !candidates.is_empty() {
        let tag_catalog::TagContextRead {
            context: tags,
            failures,
        } = tag_catalog::read_context(input.forge(), input, cancel)?;
        let fleet = read_observed_fleet(archive, input, cancel)?;
        if !fleet.complete || !failures.is_empty() || !tags.paint_scope()?.source_set_complete() {
            return Err(ReducedError::IncompleteScope(PAINTS));
        }
        let index = PaintTagIndex::new(tags.tree());
        let matches = ShipPaintMatches::read(&fleet.vehicles).map_err(CatalogError::from)?;
        for paint in candidates {
            checkpoint(cancel)?;
            let projected =
                paint.project_canonical(&matches, &index, &tags, &fleet.vehicles, cancel)?;
            let mut ship_record_indices = Vec::with_capacity(projected.owners.len());
            for owner in projected.owners {
                ships.verify(PAINTS, owner.record_index, owner.guid.get())?;
                ship_record_indices.push(owner.record_index);
            }
            staged.append(&PaintRow {
                compatibility: &projected.row,
                item_record_index: paint.record_index(),
                ship_record_indices,
            })?;
        }
    }
    let rows = staged.finish_sequence()?;
    completeness::rows(PAINTS, candidates.len(), rows.len())?;
    Ok(rows)
}
