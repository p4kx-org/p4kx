// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Physical and ordered Shop queries without field origins or dependency assessments.

use std::collections::HashMap;
use std::slice;

use p4kx_extraction::{Archive, Build, CancelToken, EvidenceStatus};

use super::shops::{Shop, ShopRegistrySelection};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::starmap_name_owners::NameInput;
use crate::catalog_queries::{ArchiveValuesOnly, DatasetAvailability, ValueSelection, ValuesOnly};
use crate::catalog_query_session;
use crate::catalog_read::original::EntryCapture;
use crate::export_entry_counts::ExportEntryCounts;
use crate::shops::row_query::{self, Completed, Selection};
use crate::{CatalogError, ExportAccountingError, StarmapTraversalBudget};

/// Reads and failures actually observed during a Shop query.
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct ShopReadObservations {
    /// Malformed registry rows skipped before selection.
    pub malformed_rows: usize,
    /// Duplicate registry keys skipped before selection.
    pub duplicate_keys: usize,
    /// Distinct selected inventory files attempted.
    pub inventory_payloads: usize,
    /// Registry, declaration and selected inventory operation counts.
    pub entries: ExportEntryCounts,
    /// Unreadable records and excluded leftovers when a location required a name survey.
    pub names: Option<ValueSelection>,
    /// A placement route or its discovery was interrupted.
    pub interrupted_placements: bool,
}

impl ShopReadObservations {
    fn observed(read: Completed) -> Self {
        let coverage = read.coverage;
        Self {
            malformed_rows: read.malformed_rows,
            duplicate_keys: read.duplicate_keys,
            inventory_payloads: coverage.inventory_payloads,
            entries: coverage.entries,
            interrupted_placements: coverage
                .names
                .as_ref()
                .is_some_and(|names| !names.routes_complete),
            names: coverage
                .names
                .map(|names| ValueSelection::physical(names.records)),
        }
    }
}

/// A physical Shop lookup without source or dependency assessment.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct ShopRowValues {
    /// Archive build, when known.
    pub build: Option<Build>,
    /// Physical registry selection.
    pub selection: ShopRegistrySelection,
    /// Registry availability independent of row admission.
    pub availability: DatasetAvailability,
    /// Observed Shop, when this node won its key.
    pub row: Option<Shop>,
    /// Operations and failures encountered during the lookup.
    pub observations: ShopReadObservations,
    /// Field origins and dependency assessment were skipped.
    pub evidence: EvidenceStatus,
}

/// A position in a values-only Shop batch.
#[derive(Debug)]
#[non_exhaustive]
pub struct ShopValueResult {
    /// Physical registry selection supplied at this position.
    pub selection: ShopRegistrySelection,
    /// Observed Shop, when this node won its key.
    pub row: Option<Shop>,
    /// Field origins and dependency assessment were skipped.
    pub evidence: EvidenceStatus,
}

/// Physical Shop selections sharing a registry and inventory scan.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct ShopRowsValues {
    /// Archive build, when known.
    pub build: Option<Build>,
    /// Registry availability, omitted for an empty request.
    pub availability: Option<DatasetAvailability>,
    /// One result per requested position, including repeats and missing nodes.
    pub rows: Vec<ShopValueResult>,
    /// Operations and failures across the entire batch.
    pub observations: ShopReadObservations,
    /// Field origins and dependency assessment were skipped.
    pub evidence: EvidenceStatus,
}

/// Terminal observations for a values-only Shop visitor.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct ShopVisitValues {
    /// Archive build, when known.
    pub build: Option<Build>,
    /// Registry availability independent of row admission.
    pub availability: DatasetAvailability,
    /// Number of emitted Shops.
    pub row_count: usize,
    /// Operations and failures encountered during the visit.
    pub observations: ShopReadObservations,
    /// Field origins and dependency assessment were skipped.
    pub evidence: EvidenceStatus,
}

impl ArchiveValuesOnly<'_> {
    /// Looks up a physical Shop, opening DataForge only for a selected Shop with a location.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn read_shop(
        &self,
        selection: ShopRegistrySelection,
        budget: StarmapTraversalBudget,
        cancel: Option<&CancelToken>,
    ) -> Result<ShopRowValues, CatalogError> {
        self.read_shops(slice::from_ref(&selection), budget, cancel)?
            .into_single()
    }

    /// Reads Shops in request order, sharing one location survey if any selected Shop needs it.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn read_shops(
        &self,
        selections: &[ShopRegistrySelection],
        budget: StarmapTraversalBudget,
        cancel: Option<&CancelToken>,
    ) -> Result<ShopRowsValues, CatalogError> {
        self.with_shop_values(cancel, |capture| {
            if selections.is_empty() {
                return Ok(ShopRowsValues::empty(self.archive));
            }
            read_selected(
                self.archive,
                selections,
                budget,
                NameInput::Standalone,
                capture,
                cancel,
            )
        })
    }

    /// Visits Shops in canonical key order, opening DataForge at the first Shop with a location.
    /// Callback results are provisional until the visit succeeds.
    ///
    /// # Errors
    /// Returns visitor errors directly and converts input, Archive change and cancellation errors.
    pub fn visit_shops<E: From<CatalogError>>(
        &self,
        budget: StarmapTraversalBudget,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&Shop) -> Result<(), E>,
    ) -> Result<ShopVisitValues, E> {
        self.with_shop_values(cancel, |capture| {
            Ok(visit_all(
                self.archive,
                budget,
                NameInput::Standalone,
                capture,
                cancel,
                visit,
            ))
        })?
    }
}

impl ValuesOnly<'_, '_> {
    /// Looks up a physical Shop without establishing absence or dependency completeness.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn read_shop(
        &self,
        selection: ShopRegistrySelection,
        budget: StarmapTraversalBudget,
        cancel: Option<&CancelToken>,
    ) -> Result<ShopRowValues, CatalogError> {
        self.read_shops(slice::from_ref(&selection), budget, cancel)?
            .into_single()
    }

    /// Reads selected Shops in request order with shared declaration and name surveys.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn read_shops(
        &self,
        selections: &[ShopRegistrySelection],
        budget: StarmapTraversalBudget,
        cancel: Option<&CancelToken>,
    ) -> Result<ShopRowsValues, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            if selections.is_empty() {
                return Ok(ShopRowsValues::empty(archive));
            }
            let origins = entry.record_values(archive)?;
            let input = OriginalCatalogInput::new(forge, &origins);
            read_selected(
                archive,
                selections,
                budget,
                NameInput::Parsed(entry.entry(), forge),
                &EntryCapture::for_input(&input),
                cancel,
            )
        })
    }

    /// Visits observed Shops in canonical key order without assessing their sources.
    ///
    /// # Errors
    /// Returns visitor errors directly and converts input, Archive change and cancellation errors.
    pub fn visit_shops<E: From<CatalogError>>(
        &self,
        budget: StarmapTraversalBudget,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&Shop) -> Result<(), E>,
    ) -> Result<ShopVisitValues, E> {
        self.parsed
            .project_fallible(cancel, |archive, entry, forge| {
                let origins = entry.record_values(archive)?;
                let input = OriginalCatalogInput::new(forge, &origins);
                visit_all(
                    archive,
                    budget,
                    NameInput::Parsed(entry.entry(), forge),
                    &EntryCapture::for_input(&input),
                    cancel,
                    visit,
                )
            })
    }
}

fn read_selected(
    archive: &Archive,
    selections: &[ShopRegistrySelection],
    budget: StarmapTraversalBudget,
    names: NameInput<'_, '_>,
    capture: &EntryCapture<'_>,
    cancel: Option<&CancelToken>,
) -> Result<ShopRowsValues, CatalogError> {
    let mut batch = ShopRowsValues::empty(archive);
    let positions = batch.request(selections, cancel)?;
    let result = row_query::rows(
        archive,
        budget,
        names,
        capture,
        cancel,
        Selection::Requested(&positions),
        |indices, shop| batch.assign(indices, shop, cancel),
    )?;
    batch.availability = Some(result.availability);
    batch.observations = ShopReadObservations::observed(result);
    Ok(batch)
}

fn visit_all<E: From<CatalogError>>(
    archive: &Archive,
    budget: StarmapTraversalBudget,
    names: NameInput<'_, '_>,
    capture: &EntryCapture<'_>,
    cancel: Option<&CancelToken>,
    mut visit: impl FnMut(&Shop) -> Result<(), E>,
) -> Result<ShopVisitValues, E> {
    let result = row_query::rows(
        archive,
        budget,
        names,
        capture,
        cancel,
        Selection::All,
        |_, shop| visit(&shop),
    )?;
    Ok(ShopVisitValues {
        build: archive.build().cloned(),
        availability: result.availability,
        row_count: result.row_count,
        observations: ShopReadObservations::observed(result),
        evidence: EvidenceStatus::Unassessed,
    })
}

impl ShopRowsValues {
    fn empty(archive: &Archive) -> Self {
        Self {
            build: archive.build().cloned(),
            availability: None,
            rows: Vec::new(),
            observations: ShopReadObservations::default(),
            evidence: EvidenceStatus::Unassessed,
        }
    }

    fn into_single(mut self) -> Result<ShopRowValues, CatalogError> {
        let (Some(result), Some(availability)) = (self.rows.pop(), self.availability) else {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        };
        Ok(ShopRowValues {
            build: self.build,
            selection: result.selection,
            availability,
            row: result.row,
            observations: self.observations,
            evidence: result.evidence,
        })
    }

    fn request(
        &mut self,
        selections: &[ShopRegistrySelection],
        cancel: Option<&CancelToken>,
    ) -> Result<HashMap<ShopRegistrySelection, Vec<usize>>, CatalogError> {
        let mut requests = HashMap::<ShopRegistrySelection, Vec<usize>>::new();
        self.rows
            .try_reserve_exact(selections.len())
            .map_err(CatalogError::SourceUseAllocation)?;
        for &selection in selections {
            catalog_query_session::checkpoint(cancel)?;
            requests
                .try_reserve(1)
                .map_err(CatalogError::SourceUseAllocation)?;
            let positions = requests.entry(selection).or_default();
            positions
                .try_reserve(1)
                .map_err(CatalogError::SourceUseAllocation)?;
            positions.push(self.rows.len());
            self.rows.push(ShopValueResult {
                selection,
                row: None,
                evidence: EvidenceStatus::Unassessed,
            });
        }
        Ok(requests)
    }

    fn assign(
        &mut self,
        positions: &[usize],
        row: Shop,
        cancel: Option<&CancelToken>,
    ) -> Result<(), CatalogError> {
        let Some((&last, repeats)) = positions.split_last() else {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        };
        for &position in repeats {
            catalog_query_session::checkpoint(cancel)?;
            self.set_row(position, row.clone())?;
        }
        self.set_row(last, row)
    }

    fn set_row(&mut self, position: usize, row: Shop) -> Result<(), CatalogError> {
        let Some(result) = self.rows.get_mut(position) else {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        };
        if result.row.replace(row).is_some() {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        Ok(())
    }
}
