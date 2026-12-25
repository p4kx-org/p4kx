// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, Build, CancelToken, DataForgeEntry, EvidenceMode, EvidenceStatus, SourceInventory,
    SourceUses,
};

use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::unlocalized_record_query::plan::{self, Plan};
use crate::catalog_queries::values_only::Batch;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
    DatasetAvailability, ParsedCatalogQueries, ValueSelection, ValuesOnly,
};
use crate::catalog_query_session;
use crate::catalog_table::CatalogTable;
use crate::catalog_v3::location_inventory_definition::{self as definition, LocationInventory};

/// Inventory declarations and observed selection failures without an assessment of origins.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct LocationInventoryValues<'source> {
    /// Originating installed Build, when known.
    pub build: Option<Build>,
    /// Requested scope of declaring Records.
    pub scope: CatalogRecordSelection,
    /// Availability of the inventory family independently of selection.
    pub availability: DatasetAvailability,
    /// Declarations in canonical GUID and physical Record order.
    pub rows: Vec<LocationInventory<'source>>,
    /// Physical selection failures and exclusions.
    pub selection: ValueSelection,
    /// Field and dependency assessment status.
    pub evidence: EvidenceStatus,
}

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
        project(
            self,
            selection,
            cancel,
            EvidenceMode::Checked,
            |batch, archive, uses| {
                let source_inventory =
                    uses.finish_with(|| catalog_query_session::checkpoint(cancel))?;
                catalog_query_session::checkpoint(cancel)?;
                Ok(inspect(LocationInventorySnapshot {
                    build: archive.build().cloned(),
                    selection,
                    table: batch.table,
                    coverage: batch.coverage,
                    source_inventory,
                }))
            },
        )
    }
}

impl ValuesOnly<'_, '_> {
    /// Supplies registration and redirect slots without field origins or dependency assessment.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_location_inventories<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(LocationInventoryValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        project(
            self.parsed,
            selection,
            cancel,
            EvidenceMode::ValuesOnly,
            |batch, archive, _| {
                catalog_query_session::checkpoint(cancel)?;
                Ok(inspect(LocationInventoryValues {
                    build: archive.build().cloned(),
                    scope: selection,
                    availability: batch.table.availability,
                    rows: batch.table.rows,
                    selection: ValueSelection::physical(batch.coverage),
                    evidence: EvidenceStatus::Unassessed,
                }))
            },
        )
    }
}

fn project<T>(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    mode: EvidenceMode,
    finish: impl FnOnce(
        Batch<'_, LocationInventory<'_>>,
        &Archive,
        &SourceUses,
    ) -> Result<T, CatalogError>,
) -> Result<T, CatalogError> {
    parsed.project(cancel, |archive, entry, forge| {
        let origins = entry.records_for(archive, mode)?;
        let input = OriginalCatalogInput::new(forge, &origins);
        let mut rows = Vec::new();
        let coverage = Plan::visit_with::<CatalogError>(
            forge,
            selection,
            cancel,
            None,
            |record, _, coverage| Ok(plan::has_type(record, definition::SOURCE_TYPE, coverage)),
            |owner, coverage| {
                catalog_query_session::checkpoint(cancel)?;
                rows.push(owner.project(&input, coverage, |tree, admission| {
                    definition::read(tree, &input, admission, cancel)
                })?);
                Ok(())
            },
        )?;
        let batch = Batch::unlocalized(definition::table(forge, rows), coverage, ());
        finish(batch, archive, &origins.uses)
    })
}
