// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::{CancelToken, Record, TreeBuilder};
use rayon::prelude::{IndexedParallelIterator, IntoParallelRefIterator, ParallelIterator};

use crate::catalog_crafting::CraftingKinds;
use crate::catalog_read_failure::CatalogReadFailure;
use crate::catalog_rows::staged::{IndexedCatalogRows, OrderedComponentRows};
use crate::catalog_v3::catalog_durability;
use crate::catalog_v3::catalog_item_alignment::ItemPortStaging;
use crate::catalog_v3::catalog_item_components::item_definition::ItemDefinitionStaging;
use crate::collected::Collected;
use crate::commodity_backfill::CommodityPresence;
use crate::entity_selection::{Selected, select};
use crate::export_field_inspection::ScanInspectionFold;
use crate::export_ledger::ExportLedger;
use crate::guid_text::GuidText;
use crate::picked::Picked;
use crate::record_read;
use crate::scan_health::{RecordEntityRows, RecordScan};

use crate::scan_signature::SlotProblem;
use crate::{CatalogError, Kind};

use super::{Scan, ScanCandidate};

impl<'f> Scan<'_, '_, 'f> {
    pub(super) fn complete(
        &self,
        records: &[Record<'f>],
        mut ledger: ExportLedger,
        failures: impl IntoIterator<Item = CatalogReadFailure<'f>>,
        slot_problem: Option<SlotProblem>,
        crafting: CraftingKinds<'f>,
    ) -> Result<Collected<'f>, CatalogError> {
        let mut inspections = ScanInspectionFold::start(&mut ledger);
        let mut collected = Collected::from_crafting(crafting);
        let scratch = std::env::temp_dir();
        let mut staging = RecordStaging::new(&scratch, self.options.cancel);
        let evidence = self.collect_records(
            records,
            &mut collected,
            &mut ledger,
            &mut inspections,
            &mut staging,
        )?;
        collected
            .entity_configurations
            .alignment
            .install_staged_ports(staging.item_ports, self.forge)?;
        collected.entity_configurations.install_staged_rows(
            staging.interactions,
            staging.inventory_bounds,
            self.forge,
        )?;
        collected.item_health = catalog_durability::finish_health(staging.health, self.forge)?;
        collected.failures.extend(failures);
        let resources = self.resource_commodities(evidence.commodities, &collected, &ledger)?;
        for pick in resources.picked {
            collected.take(pick, &mut staging.item_definitions)?;
        }
        for tags in resources.entity_tags {
            staging.entity_tags.append(tags.order_key(), &tags)?;
        }
        inspections.merge(&mut ledger, resources.ledger);
        self.stage_projection_warnings(
            &mut collected,
            &mut staging.item_definitions,
            evidence.has_signatures,
            slot_problem,
        )?;
        let inventories = Kind::ALL.into_iter().filter(|kind| {
            !kind.has_dedicated_reader() && !kind.is_derived() && self.domain.includes(*kind)
        });
        for kind in inventories {
            ledger.inventory(kind);
        }
        let mut ammo_ledger = ExportLedger::default();
        self.ammo.dependencies(
            |pick| collected.take(pick, &mut staging.item_definitions),
            &mut ammo_ledger,
        )?;
        collected.item_definitions = staging.item_definitions.finish(self.forge)?;
        collected.entity_tags = staging
            .entity_tags
            .finish(self.forge, &[p4kx_assembly::ENTITY_TYPE])?;
        inspections.merge(&mut ledger, ammo_ledger);
        collected.ledger.merge(ledger);
        Ok(collected)
    }

    fn stage_projection_warnings(
        &self,
        collected: &mut Collected<'f>,
        item_definitions: &mut ItemDefinitionStaging<'_, 'f>,
        has_signatures: bool,
        slot_problem: Option<SlotProblem>,
    ) -> Result<(), CatalogError> {
        for warning in [self.links.warning(), self.provider_dependencies.warning()?]
            .into_iter()
            .flatten()
        {
            collected.take(Picked::Warned(warning), item_definitions)?;
        }
        if self.options.filter.is_none()
            && has_signatures
            && let Some(problem) = slot_problem
        {
            collected.take(Picked::Warned(problem.warning()), item_definitions)?;
        }
        Ok(())
    }

    fn collect_records(
        &self,
        records: &[Record<'f>],
        collected: &mut Collected<'f>,
        ledger: &mut ExportLedger,
        inspections: &mut ScanInspectionFold,
        staging: &mut RecordStaging<'_, 'f>,
    ) -> Result<RecordEvidence, CatalogError> {
        let mut evidence = RecordEvidence {
            commodities: CommodityPresence::new(),
            has_signatures: false,
        };
        let window_size = record_read::window_size(records.len());
        let mut checked = Vec::new();
        let mut ship_trees = TreeBuilder::new();
        for window in records.chunks(window_size) {
            window
                .par_iter()
                .map_init(TreeBuilder::new, |trees, record| {
                    let selection = select(record, self.options.filter);
                    if matches!(selection, Ok(Some(Selected::Entity(Kind::Ships)))) {
                        // The observed ship reader attributes the first file read to its caller.
                        return None;
                    }
                    Some(self.check(trees, ScanCandidate { record, selection }))
                })
                .collect_into_vec(&mut checked);
            #[expect(
                clippy::iter_with_drain,
                reason = "reuse the indexed Rayon result buffer across scan windows"
            )]
            for (record, result) in window.iter().zip(checked.drain(..)) {
                let result = result.unwrap_or_else(|| {
                    self.check(
                        &mut ship_trees,
                        ScanCandidate {
                            record,
                            selection: Ok(Some(Selected::Entity(Kind::Ships))),
                        },
                    )
                });
                if let Some(record) = result? {
                    let RecordScan {
                        picked,
                        entity,
                        ledger: observed,
                    } = record;
                    staging.append(picked, entity, &mut evidence, collected)?;
                    inspections.merge(ledger, observed);
                }
            }
            self.original.origins().uses.compact_record_uses(|| {
                if self.options.cancel.is_some_and(CancelToken::is_cancelled) {
                    Err(CatalogError::Cancelled)
                } else {
                    Ok(())
                }
            })?;
        }
        Ok(evidence)
    }
}

struct RecordStaging<'stage, 'source> {
    item_ports: ItemPortStaging<'stage, 'source>,
    item_definitions: ItemDefinitionStaging<'stage, 'source>,
    entity_tags: IndexedCatalogRows<'stage, (GuidText, u32)>,
    interactions: OrderedComponentRows<'stage>,
    inventory_bounds: OrderedComponentRows<'stage>,
    health: OrderedComponentRows<'stage>,
}

impl<'stage, 'source> RecordStaging<'stage, 'source> {
    const fn new(directory: &'stage Path, cancel: Option<&'stage CancelToken>) -> Self {
        Self {
            item_ports: ItemPortStaging::new(directory, cancel),
            item_definitions: ItemDefinitionStaging::new(directory, cancel),
            entity_tags: IndexedCatalogRows::new(directory, cancel),
            interactions: OrderedComponentRows::new(directory, cancel),
            inventory_bounds: OrderedComponentRows::new(directory, cancel),
            health: OrderedComponentRows::new(directory, cancel),
        }
    }

    fn append(
        &mut self,
        picked: Option<Picked<'source>>,
        entity: RecordEntityRows<'source>,
        evidence: &mut RecordEvidence,
        collected: &mut Collected<'source>,
    ) -> Result<(), CatalogError> {
        if let Some(mut pick) = picked {
            evidence.observe(&mut pick);
            self.stage_health(&mut pick)?;
            collected.take(pick, &mut self.item_definitions)?;
        }
        if let Some(tags) = entity.tags {
            self.entity_tags.append(tags.order_key(), &tags)?;
        }
        let mut configurations = entity.configurations;
        configurations.alignment.stage_ports(&mut self.item_ports)?;
        configurations
            .stage_interactions(&mut self.interactions, &mut collected.interaction_presets)?;
        configurations.stage_inventory_bounds(&mut self.inventory_bounds)?;
        collected.entity_configurations.extend(configurations);
        Ok(())
    }

    fn stage_health(&mut self, mut pick: &mut Picked<'_>) -> Result<(), CatalogError> {
        loop {
            match pick {
                Picked::Crafted(inner, _) => pick = inner.as_mut(),
                Picked::Item(item) => {
                    return item.components.durability.stage_health(&mut self.health);
                }
                _ => return Ok(()),
            }
        }
    }
}

struct RecordEvidence {
    commodities: CommodityPresence,
    has_signatures: bool,
}

impl RecordEvidence {
    fn observe(&mut self, pick: &mut Picked<'_>) {
        self.commodities.observe(pick);
        self.has_signatures |=
            matches!(pick, Picked::MineableEntity(entity) if entity.has_signatures());
    }
}
