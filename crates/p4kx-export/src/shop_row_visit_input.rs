// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;

use p4kx_extraction::{Archive, CancelToken, EvidenceMode};

use super::super::{ShopRegistrySelection, ShopRowCoverage};
use crate::catalog_query_session::checkpoint;
use crate::catalog_read::original::EntryCapture;
use crate::catalog_table::DatasetAvailability;
use crate::export_ledger::{ExportLedger, SourceDisposition};
use crate::shop_inventories::Inventories;
use crate::shop_inventory_resolution::InventoryResolver;
use crate::shop_registry::{RegistryDocument, RegistryShop};
use crate::shop_summary::ShopSummary;
use crate::shops::resolution_scope::{SelectedPlacement, needed_bodies, selected_lists};
use crate::shops::row_query::input::{RegistryInput, read_registry};
use crate::shops::shop_list::{self, PreparedShop};
use crate::shops::{ShopDeclarations, record_registry};
use crate::{CatalogError, ExportAccountingError, Kind, export_health_entries};

#[derive(Clone, Copy)]
pub(crate) enum Selection<'query> {
    All,
    Requested(&'query HashMap<ShopRegistrySelection, Vec<usize>>),
}

impl<'query> Selection<'query> {
    fn positions(self, entry: Option<usize>, row: &RegistryShop) -> Option<&'query [usize]> {
        match self {
            Self::All => Some(&[]),
            Self::Requested(requests) => {
                let key = ShopRegistrySelection::new(
                    u32::try_from(entry?).ok()?,
                    row.id_origin.node_index()?,
                );
                requests.get(&key).map(Vec::as_slice)
            }
        }
    }
}

pub(crate) struct Completed {
    pub(crate) availability: DatasetAvailability,
    pub(crate) row_count: usize,
    pub(crate) duplicate_keys: usize,
    pub(crate) malformed_rows: usize,
    pub(crate) coverage: ShopRowCoverage,
}

struct Scope<'input, 'archive> {
    archive: &'input Archive,
    capture: &'input EntryCapture<'archive>,
    cancel: Option<&'input CancelToken>,
    ledger: ExportLedger,
    summary: ShopSummary,
    declarations_complete: Option<bool>,
    inventory_payloads: usize,
}

pub(super) fn visit<E: From<CatalogError>>(
    archive: &Archive,
    capture: &EntryCapture<'_>,
    cancel: Option<&CancelToken>,
    selection: Selection<'_>,
    emit: impl FnMut(&[usize], PreparedShop) -> Result<(), E>,
) -> Result<Completed, E> {
    let mut scope = Scope {
        archive,
        capture,
        cancel,
        ledger: ExportLedger::default(),
        summary: ShopSummary::default(),
        declarations_complete: None,
        inventory_payloads: 0,
    };
    scope.ledger.inventory(Kind::Shops);
    let RegistryInput {
        document,
        availability,
        directory_complete,
    } = read_registry(archive, capture, &mut scope.summary, &mut scope.ledger)?;
    let (row_count, registry_complete) = match document {
        Some(document) => scope.visit_document(document, selection, emit)?,
        None => (0, matches!(availability, DatasetAvailability::Absent)),
    };
    let entries =
        export_health_entries::compile(scope.ledger.entries).map_err(CatalogError::from)?;
    Ok(Completed {
        availability,
        row_count,
        duplicate_keys: scope.summary.duplicate,
        malformed_rows: scope.summary.malformed,
        coverage: ShopRowCoverage {
            registry_complete: directory_complete && registry_complete,
            declarations_complete: scope.declarations_complete,
            inventory_payloads: scope.inventory_payloads,
            names: None,
            entries: export_health_entries::counts(Kind::Shops, &entries.sources)
                .map_err(CatalogError::from)?,
        },
    })
}

impl Scope<'_, '_> {
    fn visit_document<E: From<CatalogError>>(
        &mut self,
        document: RegistryDocument,
        selection: Selection<'_>,
        emit: impl FnMut(&[usize], PreparedShop) -> Result<(), E>,
    ) -> Result<(usize, bool), E> {
        let RegistryDocument {
            rows,
            source,
            complete,
        } = document;
        let entry = source.receipt().entry_index();
        let mut admitted = Vec::new();
        let disposition =
            shop_list::visit_registry(&rows, &mut self.summary, |raw, placement, _| {
                checkpoint(self.cancel)?;
                if selection.positions(entry, raw).is_none() {
                    return Ok(());
                }
                admitted
                    .try_reserve(1)
                    .map_err(CatalogError::SourceUseAllocation)?;
                admitted.push((raw, placement));
                Ok(())
            })?;
        record_registry(source, disposition, &mut self.ledger);
        if matches!(selection, Selection::All) {
            admitted.sort_unstable_by(|left, right| left.1.key.cmp(&right.1.key));
        }
        let row_count = admitted.len();
        if !admitted.is_empty() {
            self.visit_admitted(admitted, entry, selection, emit)?;
        }
        Ok((
            row_count,
            complete && disposition == SourceDisposition::Projected,
        ))
    }

    fn visit_admitted<E: From<CatalogError>>(
        &mut self,
        admitted: Vec<SelectedPlacement<'_>>,
        entry: Option<usize>,
        selection: Selection<'_>,
        mut emit: impl FnMut(&[usize], PreparedShop) -> Result<(), E>,
    ) -> Result<(), E> {
        let declarations =
            ShopDeclarations::read(self.archive, self.cancel, self.capture, &mut self.summary)?;
        let sources = self.capture.source_uses();
        let checked = sources.evidence_mode() == EvidenceMode::Checked;
        let complete = checked.then(|| declarations.complete());
        let ShopDeclarations {
            containers,
            prefabs,
            ..
        } = declarations;
        let needed = needed_bodies(&containers, &admitted);
        let (mut inventories, payloads) = Inventories::prepare_shops(
            self.archive,
            |stem| needed.contains(stem),
            self.capture,
            &mut self.ledger,
            self.cancel,
        )?;
        let lists = selected_lists(
            &containers,
            &mut inventories,
            &mut self.ledger,
            |_, stem| needed.contains(stem),
        )?;
        let resolver = InventoryResolver::new(
            &containers,
            &inventories,
            &lists,
            &prefabs,
            self.capture,
            complete.unwrap_or(false),
        );
        for (raw, placement) in admitted {
            checkpoint(self.cancel)?;
            let positions = selection
                .positions(entry, raw)
                .ok_or_else(|| CatalogError::from(ExportAccountingError::ConflictingSourceDatum))?;
            let cells = resolver.shop_cells(raw, &placement.key, &placement.entity_guid)?;
            emit(
                positions,
                shop_list::prepare(raw, placement, &containers, cells, sources)?,
            )?;
        }
        self.declarations_complete = complete;
        self.inventory_payloads = payloads;
        self.ledger.merge(containers.ledger);
        self.ledger.merge(prefabs.ledger);
        Ok(())
    }
}
