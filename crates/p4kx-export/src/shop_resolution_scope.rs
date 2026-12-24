// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_assembly::ArchiveFiles;
use p4kx_extraction::{
    Archive, ArchiveWatch, Build, CancelToken, EvidenceMode, EvidenceStatus, FieldOrigin,
    ProvenanceMode, SourceInventory,
};

use super::{Lists, ShopDeclarations, record_registry, shop_list};
use crate::catalog_query_session::checkpoint;
use crate::catalog_read::original::{EntryCapture, with_entry_capture_mode};
use crate::catalog_table::DatasetAvailability;
use crate::export_entry_counts::ExportEntryCounts;
use crate::export_ledger::{ExportLedger, SourceDisposition};
use crate::shop_containers::{Component, Containers, Inventory};
use crate::shop_inventories::{Inventories, is_placeholder};
use crate::shop_inventory_path::DeclarationRead;
use crate::shop_inventory_resolution::{InventoryResolver, ShopInventoryResolution};
use crate::shop_registry::{self, RegistryNeed, RegistryShop};
use crate::shop_summary::ShopSummary;
use crate::{CatalogError, Kind, export_health_entries};

/// Selects admitted shop inventory resolution rows.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum ShopResolutionSelection<'query> {
    /// Every admitted registry placement.
    All,
    /// The exact canonical key from `shopKey`, including the full normalized ID chain.
    Key(&'query str),
}

impl ShopResolutionSelection<'_> {
    fn includes(self, key: &str) -> bool {
        match self {
            Self::All => true,
            Self::Key(wanted) => key == wanted,
        }
    }
}

/// Archive searches needed to resolve at least one selected registry row.
#[derive(Debug)]
#[non_exhaustive]
pub struct ShopResolutionDiscovery {
    /// Original inventory directory survey and its observed completeness.
    pub inventory_directory: FieldOrigin,
    /// Whether all admitted declaration sources were scanned and attributed.
    pub declarations_complete: bool,
    /// Unique inventory payloads consulted for the selected rows, including failed reads.
    pub inventory_payloads: usize,
}

/// Registry and Archive coverage for this particular resolution query.
#[derive(Debug)]
#[non_exhaustive]
pub struct ShopInventoryResolutionCoverage {
    /// Whether registry selection and admission completed, including a proven absence.
    pub registry_complete: bool,
    /// Declaration and inventory discovery, when any registry rows require resolution.
    pub discovery: Option<ShopResolutionDiscovery>,
    /// Read and projection outcomes for registry, declarations and selected inventory dependencies.
    pub entries: ExportEntryCounts,
}

/// Canonical offline inventory resolution rows with encryption markers.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct ShopInventoryResolutionSnapshot {
    /// The Build identified by this Archive, when available.
    pub build: Option<Build>,
    /// Availability of the source table, independently of how many keys match.
    pub availability: DatasetAvailability,
    /// Selected rows in canonical shop-key order.
    pub rows: Vec<ShopInventoryResolution>,
    /// Empty source inventory for this marker-only query.
    pub source_inventory: SourceInventory,
    /// Observations made within this query's scope.
    pub coverage: ShopInventoryResolutionCoverage,
}

/// Observed declarations and physical targets without dependency assessment.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct ShopInventoryResolutionValues {
    /// Archive build, when known.
    pub build: Option<Build>,
    /// Registry availability independent of key selection.
    pub availability: DatasetAvailability,
    /// Inventory outcomes in canonical shop-key order.
    pub rows: Vec<ShopInventoryResolution>,
    /// Distinct payloads attempted, omitted when no placement required discovery.
    pub inventory_payloads: Option<usize>,
    /// Observed registry, declaration and inventory operations.
    pub entries: ExportEntryCounts,
    /// Field origins and dependency assessment were skipped.
    pub evidence: EvidenceStatus,
}

pub(crate) fn values(
    archive: &Archive,
    selection: ShopResolutionSelection<'_>,
    capture: &EntryCapture<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ShopInventoryResolutionValues, CatalogError> {
    let resolved = read_scope(archive, selection, capture, cancel)?;
    let sources = export_health_entries::compile(resolved.ledger.entries)?;
    Ok(ShopInventoryResolutionValues {
        build: archive.build().cloned(),
        availability: resolved.availability,
        rows: resolved.rows,
        inventory_payloads: resolved.inventory_payloads,
        entries: export_health_entries::counts(Kind::Shops, &sources.sources)?,
        evidence: EvidenceStatus::Unassessed,
    })
}

/// Reads canonical offline shop inventory resolution from the Archive.
///
/// Both selections use canonical registry admission. Resolving any selected placement searches all
/// admitted container and prefab declarations for competing sources, and reads only unique
/// non-placeholder inventory payloads that can affect a selected row. Source failures stay visible
/// in coverage and in the affected rows. The query uses neither DataForge nor starmap linking.
///
/// # Errors
/// Returns an Archive-change, source-accounting, allocation or cancellation error.
pub fn read_shop_inventory_resolutions(
    archive: &Archive,
    selection: ShopResolutionSelection<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ShopInventoryResolutionSnapshot, CatalogError> {
    checkpoint(cancel)?;
    let watch = ArchiveWatch::new(archive);
    watch.check()?;
    let snapshot = with_entry_capture_mode(archive, ProvenanceMode::MarkersOnly, |capture| {
        let resolved = read_scope(archive, selection, capture, cancel)?;
        let sources = export_health_entries::compile(resolved.ledger.entries)?;
        let entries = export_health_entries::counts(Kind::Shops, &sources.sources)?;
        let source_inventory = capture.source_uses().finish_with(|| checkpoint(cancel))?;
        Ok(ShopInventoryResolutionSnapshot {
            build: archive.build().cloned(),
            availability: resolved.availability,
            rows: resolved.rows,
            source_inventory,
            coverage: ShopInventoryResolutionCoverage {
                registry_complete: resolved.registry_complete,
                discovery: resolved.discovery,
                entries,
            },
        })
    });
    watch.check()?;
    checkpoint(cancel)?;
    snapshot
}

struct ScopeRead {
    availability: DatasetAvailability,
    registry_complete: bool,
    discovery: Option<ShopResolutionDiscovery>,
    inventory_payloads: Option<usize>,
    rows: Vec<ShopInventoryResolution>,
    ledger: ExportLedger,
}

pub(super) type SelectedPlacement<'registry> = (&'registry RegistryShop, shop_list::ShopPlacement);

fn read_scope(
    archive: &Archive,
    selection: ShopResolutionSelection<'_>,
    capture: &EntryCapture<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ScopeRead, CatalogError> {
    let mut summary = ShopSummary::default();
    let mut read = ScopeRead {
        availability: DatasetAvailability::Unavailable,
        registry_complete: false,
        discovery: None,
        inventory_payloads: None,
        rows: Vec::new(),
        ledger: ExportLedger::default(),
    };
    read.ledger.inventory(Kind::Shops);
    let registry = shop_registry::read_source(
        archive,
        &ArchiveFiles::new(archive),
        RegistryNeed::Optional,
        &mut summary,
        &mut read.ledger,
        capture,
    )?;
    let checked = capture.source_uses().evidence_mode() == EvidenceMode::Checked;
    let Some(shop_registry::RegistryDocument {
        rows: registry,
        source: registry_source,
        complete: registry_complete,
    }) = registry
    else {
        if summary.registry_missing && crate::export_archive_health::inventory(archive).is_none() {
            read.registry_complete = checked;
            read.availability = DatasetAvailability::Absent;
        }
        return Ok(read);
    };
    read.availability = DatasetAvailability::Available;
    let (placements, disposition) = selection.placements(&registry, &mut summary, cancel)?;
    read.registry_complete = checked
        && registry_complete
        && disposition == SourceDisposition::Projected
        && crate::export_archive_health::inventory(archive).is_none();
    record_registry(registry_source, disposition, &mut read.ledger);
    if !placements.is_empty() {
        let declarations = ShopDeclarations::read_for(
            archive,
            cancel,
            DeclarationRead::Candidates(capture),
            &mut summary,
        )?;
        read.resolve(archive, declarations, &placements, capture, cancel)?;
    }
    Ok(read)
}

impl ShopResolutionSelection<'_> {
    fn placements<'registry>(
        self,
        registry: &'registry [RegistryShop],
        summary: &mut ShopSummary,
        cancel: Option<&CancelToken>,
    ) -> Result<(Vec<SelectedPlacement<'registry>>, SourceDisposition), CatalogError> {
        let mut placements = Vec::new();
        let disposition = shop_list::visit_registry(registry, summary, |raw, placement, _| {
            checkpoint(cancel)?;
            if self.includes(&placement.key) {
                placements
                    .try_reserve(1)
                    .map_err(CatalogError::SourceUseAllocation)?;
                placements.push((raw, placement));
            }
            Ok(())
        })?;
        Ok((placements, disposition))
    }
}

impl ScopeRead {
    fn resolve(
        &mut self,
        archive: &Archive,
        declarations: ShopDeclarations,
        placements: &[SelectedPlacement<'_>],
        capture: &EntryCapture<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<(), CatalogError> {
        let checked = capture.source_uses().evidence_mode() == EvidenceMode::Checked;
        let declarations_complete = checked && declarations.complete();
        let ShopDeclarations {
            containers,
            prefabs,
            ..
        } = declarations;
        let needed = needed_bodies(&containers, placements);
        let targets = (!checked)
            .then(|| target_stems(&containers, placements, cancel))
            .transpose()?;
        let (mut inventories, inventory_payloads) = Inventories::prepare_resolution(
            archive,
            &needed,
            targets.as_ref(),
            capture,
            &mut self.ledger,
            cancel,
        )?;
        let lists = selected_lists(
            &containers,
            &mut inventories,
            &mut self.ledger,
            |files, stem| needed.contains(stem) && files.files(stem).len() <= 1,
        )?;
        let resolver = InventoryResolver::new(
            &containers,
            &inventories,
            &lists,
            &prefabs,
            capture,
            declarations_complete,
        );
        self.rows
            .try_reserve_exact(placements.len())
            .map_err(CatalogError::SourceUseAllocation)?;
        for (raw, placement) in placements {
            checkpoint(cancel)?;
            self.rows
                .push(resolver.row(raw, &placement.key, &placement.entity_guid)?);
        }
        shop_list::sort_resolutions(&mut self.rows);
        self.inventory_payloads = Some(inventory_payloads);
        self.discovery = checked.then(|| ShopResolutionDiscovery {
            inventory_directory: inventories.directory_origin().clone(),
            declarations_complete,
            inventory_payloads,
        });
        self.ledger.merge(containers.ledger);
        self.ledger.merge(prefabs.ledger);
        Ok(())
    }
}

fn target_stems<'scope>(
    containers: &'scope Containers,
    placements: &[SelectedPlacement<'_>],
    cancel: Option<&CancelToken>,
) -> Result<BTreeSet<&'scope str>, CatalogError> {
    let mut targets = BTreeSet::new();
    for (_, placement) in placements {
        checkpoint(cancel)?;
        let Some((components, observed)) =
            containers.inventory_observations(&placement.entity_guid)
        else {
            continue;
        };
        for component in components {
            if let Component::File(stem) = component {
                targets.insert(stem.as_str());
            }
        }
        targets.extend(
            observed
                .conflict_paths
                .iter()
                .map(|path| path.stem.as_str()),
        );
    }
    Ok(targets)
}

pub(super) fn needed_bodies<'scope>(
    containers: &'scope Containers,
    placements: &[SelectedPlacement<'_>],
) -> BTreeSet<&'scope str> {
    placements
        .iter()
        .filter_map(
            |(_, placement)| match containers.inventory(&placement.entity_guid) {
                Inventory::One(stem) if !is_placeholder(stem) => Some(stem),
                _ => None,
            },
        )
        .collect()
}

pub(super) fn selected_lists<'scope>(
    containers: &'scope Containers,
    inventories: &mut Inventories,
    ledger: &mut ExportLedger,
    includes: impl Fn(&Inventories, &str) -> bool,
) -> Result<Lists<'scope>, CatalogError> {
    let mut lists = Lists::new();
    for (stem, selection) in containers.inventory_selections()? {
        if includes(inventories, stem) {
            lists.insert(stem, inventories.items(&selection, ledger)?);
        }
    }
    Ok(lists)
}
