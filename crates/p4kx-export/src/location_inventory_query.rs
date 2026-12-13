// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, Build, CancelToken, DataForgeEntry, SourceInventory};

use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::unlocalized_record_query::plan::Plan;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
    DatasetAvailability, ParsedCatalogQueries,
};
use crate::catalog_query_session::checkpoint;
use crate::catalog_table::CatalogTable;
use crate::catalog_v3::location_inventory_definition::{self as definition, LocationInventory};
use crate::record_observation::RecordObservation;

/// Selected inventory declarations and their physical read coverage.
#[derive(Debug)]
#[must_use]
pub struct LocationInventorySnapshot<'source> {
    build: Option<Build>,
    selection: CatalogRecordSelection,
    table: CatalogTable<LocationInventory<'source>>,
    coverage: CatalogRecordCoverage,
    source_inventory: SourceInventory,
}

impl<'source> LocationInventorySnapshot<'source> {
    /// Identifies the originating installed Build when available.
    #[must_use]
    pub const fn build(&self) -> Option<&Build> {
        self.build.as_ref()
    }

    /// Returns the requested inventory declaration scope.
    #[must_use]
    pub const fn selection(&self) -> CatalogRecordSelection {
        self.selection
    }

    /// Reports whether the source declares this family, independently of selection.
    #[must_use]
    pub const fn availability(&self) -> DatasetAvailability {
        self.table.availability
    }

    /// Borrows declarations ordered by textual GUID and then physical Record index.
    #[must_use]
    pub fn rows(&self) -> &[LocationInventory<'source>] {
        &self.table.rows
    }

    /// Reports header, body and field projection gaps.
    #[must_use]
    pub const fn coverage(&self) -> &CatalogRecordCoverage {
        &self.coverage
    }

    /// Borrows the empty source inventory of this marker-only result.
    #[must_use]
    pub const fn source_inventory(&self) -> &SourceInventory {
        &self.source_inventory
    }
}

/// Supplies original player inventory registrations and explicit redirects to a callback.
///
/// Selection addresses the declaring Records. Inspect each location Reference for its own
/// physical Starmap target and resolution status. Publish results after outer success.
///
/// # Errors
/// Returns input, source, cancellation or Archive change errors.
pub fn with_location_inventories<T>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(LocationInventorySnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .with_location_inventories(selection, cancel, inspect)
}

/// Supplies inventory declarations using an already decoded Entry of the same Archive.
///
/// # Errors
/// Returns the errors of [`with_location_inventories`] or an Entry origin mismatch.
pub fn with_location_inventories_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(LocationInventorySnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .with_location_inventories(selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies inventory declarations from this session without loading localization.
    ///
    /// # Errors
    /// Returns the errors of [`with_location_inventories`].
    pub fn with_location_inventories<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(LocationInventorySnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_location_inventories(selection, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies inventory declarations from the shared parsed DataForge.
    ///
    /// # Errors
    /// Returns the errors of [`with_location_inventories`].
    pub fn with_location_inventories<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(LocationInventorySnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            let mut plan = Plan::read_type(forge, definition::SOURCE_TYPE, selection, cancel)?;
            let origins = entry.records(archive)?;
            let input = OriginalCatalogInput::new(forge, &origins);
            let mut definitions = Vec::with_capacity(plan.owners.len());
            for owner in plan.owners {
                checkpoint(cancel)?;
                let admission = RecordObservation::capture(&input, &owner.record)?;
                let (row, notes) = definition::read(&owner.tree, &input, &admission, cancel)?;
                if notes
                    .iter()
                    .any(|note| note.description().issue.blocks_projection())
                {
                    plan.coverage.incomplete_fields.push(owner.record.index());
                }
                definitions.push(row);
            }
            let table = definition::table(forge, definitions);
            let source_inventory = origins.uses.finish_with(|| checkpoint(cancel))?;
            checkpoint(cancel)?;
            Ok(inspect(LocationInventorySnapshot {
                build: archive.build().cloned(),
                selection,
                table,
                coverage: plan.coverage,
                source_inventory,
            }))
        })
    }
}
