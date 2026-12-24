// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;

use p4kx_assembly::ArchiveFiles;
use p4kx_extraction::{Archive, CancelToken};

use crate::catalog_read::original::{EntryCapture, EntryDiagnosis};
use crate::catalog_table::{CatalogTable, DatasetAvailability};
use crate::collected::Collected;
use crate::contract::{Shop, StarmapObject};
use crate::entry_source::EntrySource;
use crate::export_diagnostic::ExportDiagnosticCode;
use crate::export_ledger::{ExportLedger, SourceDisposition};
use crate::shop_containers::Containers;
use crate::shop_entry_read;
use crate::shop_inventories::{Inventories, ItemList, PreparedInventories, is_placeholder};
use crate::shop_inventory_path::DeclarationRead;
use crate::shop_inventory_resolution::{InventoryResolver, ShopInventoryResolution};
use crate::shop_links::{Links, ShopLinkSubject};
use crate::shop_prefabs::Prefabs;
#[cfg(test)]
use crate::shop_registry::RegistryShop;
use crate::shop_registry::{self, RegistryNeed};
use crate::shop_summary::ShopSummary;
use crate::starmap_containers::Placements;
use crate::{CatalogError, CatalogOptions, Kind};

/// The shop registry of the layer recovery data.
pub(crate) const REGISTRY: &str = "Data\\Libs\\CosmoTools\\LayerRecovery\\LayerBackups.xml";

#[path = "shop_resolution_scope.rs"]
pub(crate) mod resolution_scope;
#[path = "shop_row_query.rs"]
pub(crate) mod row_query;
#[path = "shop_list.rs"]
mod shop_list;
#[cfg(test)]
use shop_list::read as list;

/// The shops of the catalog and what reading them found.
pub(crate) struct Built {
    pub(crate) ledger: ExportLedger,
    pub(crate) shops: Vec<Shop>,
    pub(crate) resolutions: CatalogTable<ShopInventoryResolution>,
    pub(crate) summary: ShopSummary,
    pub(crate) unreadable_inventories: Vec<String>,
}

impl Built {
    const fn without_registry(summary: ShopSummary, ledger: ExportLedger) -> Self {
        let availability = if summary.registry_missing {
            DatasetAvailability::Absent
        } else {
            DatasetAvailability::Unavailable
        };
        Self {
            ledger,
            shops: Vec::new(),
            resolutions: CatalogTable::empty(availability),
            summary,
            unreadable_inventories: Vec::new(),
        }
    }
}

struct ShopDeclarations {
    directory_complete: bool,
    containers: Containers,
    prefabs: Prefabs,
}

impl ShopDeclarations {
    fn read(
        archive: &Archive,
        cancel: Option<&CancelToken>,
        capture: &EntryCapture<'_>,
        summary: &mut ShopSummary,
    ) -> Result<Self, CatalogError> {
        Self::read_for(archive, cancel, capture.into(), summary)
    }

    fn read_for(
        archive: &Archive,
        cancel: Option<&CancelToken>,
        declarations: DeclarationRead<'_, '_>,
        summary: &mut ShopSummary,
    ) -> Result<Self, CatalogError> {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(CatalogError::Cancelled);
        }
        let mut containers = Containers::read(archive, cancel, declarations)?;
        let mut prefabs = Prefabs::read(archive, cancel, declarations)?;
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(CatalogError::Cancelled);
        }
        summary.count_sources(&containers, &prefabs);
        summary.prefab_ambiguous =
            containers.add_prefabs(std::mem::take(&mut prefabs.by_entity))?;
        Ok(Self {
            directory_complete: crate::export_archive_health::inventory(archive).is_none(),
            containers,
            prefabs,
        })
    }

    fn complete(&self) -> bool {
        self.directory_complete
            && !self
                .containers
                .ledger
                .incomplete_inventories
                .contains(&Kind::Shops)
            && !self
                .prefabs
                .ledger
                .incomplete_inventories
                .contains(&Kind::Shops)
            && !self.containers.unattributed_declarations
            && !self.prefabs.unattributed_declarations
    }
}

/// Reads the shop registry and the shop containers into `collected` and returns the counts. With
/// a Filter no shop is read: shops are selected by no record path.
pub(crate) fn add_shops(
    archive: &Archive,
    files: &ArchiveFiles<'_>,
    collected: &mut Collected<'_>,
    (options, capture, placements): (&CatalogOptions<'_>, &EntryCapture<'_>, &Placements),
) -> Result<ShopSummary, CatalogError> {
    let PreparedInventories {
        table,
        ledger,
        mut inventories,
    } = Inventories::prepare(archive, capture, options.cancel)?;
    collected.shop_inventories = table;
    collected.ledger.merge(ledger);
    if options.filter.is_some() {
        collected.ledger.inventory(Kind::Shops);
        collected.shop_inventory_resolution.availability = DatasetAvailability::Unavailable;
        return Ok(ShopSummary::default());
    }
    let names_complete = placements
        .name_coverage
        .complete_for_lookup(placements.counts, &collected.ledger);
    let built = shops(
        archive,
        files,
        (&collected.starmap_objects, names_complete),
        options.cancel,
        capture,
        &mut inventories,
    )?;
    collected.ledger.merge(built.ledger);
    let summary = built.summary;
    summary.record_warnings(
        !collected.starmap_objects.is_empty(),
        built.unreadable_inventories,
        &mut collected.warnings,
    );
    collected.shops = built.shops;
    collected.shop_inventory_resolution = built.resolutions;
    Ok(summary)
}

/// Reads the shop registry of `archive` and the shop containers, and links each shop's location
/// to the starmap object of `starmap` that carries its name.
pub(crate) fn shops(
    archive: &Archive,
    files: &ArchiveFiles<'_>,
    (starmap, names_complete): (&[StarmapObject<'_>], bool),
    cancel: Option<&CancelToken>,
    capture: &EntryCapture<'_>,
    inventories: &mut Inventories,
) -> Result<Built, CatalogError> {
    let mut summary = ShopSummary::default();
    let mut ledger = ExportLedger::default();
    ledger.inventory(Kind::Shops);
    let need = if starmap.is_empty() {
        RegistryNeed::Optional
    } else {
        RegistryNeed::Required
    };
    let registry =
        shop_registry::read_source(archive, files, need, &mut summary, &mut ledger, capture)?;
    let Some(shop_registry::RegistryDocument {
        rows: registry,
        source: registry_source,
        ..
    }) = registry
    else {
        return Ok(Built::without_registry(summary, ledger));
    };
    let declarations = ShopDeclarations::read(archive, cancel, capture, &mut summary)?;
    let declaration_complete = declarations.complete();
    let ShopDeclarations {
        containers,
        prefabs,
        ..
    } = declarations;
    summary.registry_entries = registry.len();
    let links = Links::new(starmap.iter().map(ShopLinkSubject::from), names_complete);
    let lists = inventory_lists(&containers, inventories, &mut summary, &mut ledger)?;
    let unreadable_inventories = unreadable_details(&lists);

    let resolver = InventoryResolver::new(
        &containers,
        inventories,
        &lists,
        &prefabs,
        capture,
        declaration_complete,
    );
    let (projected, resolutions) = shop_list::with_resolutions(
        &registry,
        &containers,
        &links,
        &lists,
        &mut summary,
        &resolver,
        capture.source_uses(),
    )?;
    record_registry(registry_source, projected.disposition, &mut ledger);
    ledger.merge(containers.ledger);
    ledger.merge(prefabs.ledger);
    Ok(Built {
        ledger,
        shops: projected.shops,
        resolutions: CatalogTable {
            availability: DatasetAvailability::Available,
            rows: resolutions,
        },
        summary,
        unreadable_inventories,
    })
}

fn inventory_lists<'a>(
    containers: &'a Containers,
    inventories: &mut Inventories,
    summary: &mut ShopSummary,
    ledger: &mut ExportLedger,
) -> Result<Lists<'a>, CatalogError> {
    let lists: Lists<'_> = containers
        .inventory_selections()?
        .into_iter()
        .filter(|(stem, _)| !is_placeholder(stem))
        .map(|(stem, selection)| {
            inventories
                .items(&selection, ledger)
                .map(|items| (stem, items))
        })
        .collect::<Result<_, CatalogError>>()?;
    summary.soc_components = containers.components;
    summary.inventories_named = containers.inventory_stems().len();
    summary.inventories_in_archive = inventories.count();
    summary.inventories_unreadable = lists
        .values()
        .filter(|list| list.unreadable_reason().is_some())
        .count();
    summary.inventories_empty_source = lists
        .values()
        .filter(|list| matches!(list, ItemList::EmptySource(_)))
        .count();
    summary.inventories_missing = lists
        .values()
        .filter(|list| **list == ItemList::Missing)
        .count();
    summary.item_ids_dropped = lists
        .values()
        .map(|list| match list {
            ItemList::Items { dropped, .. } => *dropped,
            ItemList::Missing | ItemList::EmptySource(_) | ItemList::Unreadable(_) => 0,
        })
        .sum();
    Ok(lists)
}

fn record_registry(source: EntrySource, disposition: SourceDisposition, ledger: &mut ExportLedger) {
    let diagnosis = if disposition == SourceDisposition::ProjectionFailed {
        shop_entry_read::diagnosis(
            ExportDiagnosticCode::MalformedSource,
            "ShopBackup.ID/SuperName",
        )
    } else {
        EntryDiagnosis::default()
    };
    source.diagnosed(ledger, Kind::Shops, disposition, diagnosis);
}

/// Returns the reasons of the unreadable lists of `lists`, ordered and without repeats.
fn unreadable_details(lists: &Lists<'_>) -> Vec<String> {
    let mut details: Vec<String> = lists
        .values()
        .filter_map(|list| list.unreadable_reason().map(str::to_owned))
        .collect();
    details.sort_unstable();
    details.dedup();
    details
}

type Lists<'a> = HashMap<&'a str, ItemList>;

#[cfg(test)]
mod tests;
