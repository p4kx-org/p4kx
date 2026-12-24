// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, Build, CancelToken, DataForge, EvidenceMode, EvidenceStatus, SourceUses,
};

use super::EquipmentSnapshot;
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_origins::CatalogOrigins;
pub(super) use crate::catalog_queries::ValuesOnly;
use crate::catalog_queries::{CatalogRecordSelection, DatasetAvailability, ValueSelection};
use crate::catalog_query_session::{self, CatalogQuerySource};
use crate::catalog_v3::component_sources::PhysicalComponent;

/// Physical component values without a source inventory or field assessment.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct ComponentValues<'archive, Row> {
    /// Build of the selected Archive.
    pub build: Option<&'archive Build>,
    /// Presence of the component declaration in the original schema.
    pub availability: DatasetAvailability,
    /// Matching components in physical owner and array order.
    pub rows: Vec<Row>,
    /// Physical selection failures, independent of field completeness.
    pub selection: ValueSelection,
    /// Origin and dependency assessment status for this read.
    pub evidence: EvidenceStatus,
}

macro_rules! equipment_component_query {
    ($family:ty, $row:ident, $snapshot:ident, $with:ident, $from:ident) => {
        /// Authored component rows and the scope of their original evidence.
        pub type $snapshot<'source> = EquipmentSnapshot<'source, $row<'source>>;

        /// Reads the selected physical components from the Archive.
        ///
        /// # Errors
        /// Returns source evidence, Archive-change or cancellation errors.
        pub fn $with<T>(
            archive: &Archive,
            selection: CatalogRecordSelection,
            cancel: Option<&CancelToken>,
            inspect: impl FnOnce($snapshot<'_>) -> T,
        ) -> Result<T, CatalogError> {
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
                .$with(selection, cancel, inspect)
        }

        /// Reads the selected components using an already decoded Entry from this Archive.
        ///
        /// # Errors
        /// Returns query errors or a source-origin mismatch for a foreign Entry.
        pub fn $from<T>(
            archive: &Archive,
            entry: &DataForgeEntry,
            selection: CatalogRecordSelection,
            cancel: Option<&CancelToken>,
            inspect: impl FnOnce($snapshot<'_>) -> T,
        ) -> Result<T, CatalogError> {
            CatalogQuerySession::from_entry(
                archive,
                entry,
                CatalogLanguageSelection::Selected(&[]),
                cancel,
            )?
            .$with(selection, cancel, inspect)
        }

        impl CatalogQuerySession<'_> {
            /// Reads the selected physical components through this Archive session.
            ///
            /// # Errors
            /// Returns query errors, Archive change or cancellation.
            pub fn $with<T>(
                &self,
                selection: CatalogRecordSelection,
                cancel: Option<&CancelToken>,
                inspect: impl FnOnce($snapshot<'_>) -> T,
            ) -> Result<T, CatalogError> {
                self.parsed(cancel)?.$with(selection, cancel, inspect)
            }
        }

        impl super::component_query::ValuesOnly<'_, '_> {
            /// Reads component values without field origins or a completeness assessment.
            ///
            /// # Errors
            /// Returns input, Archive-change or cancellation errors.
            pub fn $with<T>(
                &self,
                selection: CatalogRecordSelection,
                cancel: Option<&CancelToken>,
                inspect: impl FnOnce(super::ComponentValues<'_, $row<'_>>) -> T,
            ) -> Result<T, CatalogError> {
                self.parsed.project(cancel, |archive, entry, forge| {
                    super::component_query::with_values::<$family, T>(
                        archive, entry, forge, selection, cancel, inspect,
                    )
                })
            }
        }

        impl ParsedCatalogQueries<'_> {
            /// Reads the selected physical components from this parsed DataForge.
            ///
            /// # Errors
            /// Returns query errors, Archive change or cancellation.
            pub fn $with<T>(
                &self,
                selection: CatalogRecordSelection,
                cancel: Option<&CancelToken>,
                inspect: impl FnOnce($snapshot<'_>) -> T,
            ) -> Result<T, CatalogError> {
                self.project(cancel, |archive, entry, forge| {
                    super::component_query::with_parsed::<$family, T>(
                        archive, entry, forge, selection, cancel, inspect,
                    )
                })
            }
        }
    };
}

pub(super) use equipment_component_query;

pub(super) fn with_values<F: PhysicalComponent, T>(
    archive: &Archive,
    entry: CatalogQuerySource<'_>,
    forge: &DataForge<'_>,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl for<'source> FnOnce(ComponentValues<'_, F::Row<'source>>) -> T,
) -> Result<T, CatalogError> {
    let origins = CatalogOrigins::for_archive_records_with_uses(
        archive,
        entry.entry(),
        SourceUses::for_field_projection(EvidenceMode::ValuesOnly),
    )?;
    let input = OriginalCatalogInput::new(forge, &origins);
    let (table, coverage) = F::query(forge, &input, selection, cancel)?;
    catalog_query_session::checkpoint(cancel)?;
    Ok(inspect(ComponentValues {
        build: archive.build(),
        availability: table.availability,
        rows: table.rows,
        selection: ValueSelection::physical(coverage),
        evidence: EvidenceStatus::Unassessed,
    }))
}

pub(super) fn with_parsed<F: PhysicalComponent, T>(
    archive: &Archive,
    entry: CatalogQuerySource<'_>,
    forge: &DataForge<'_>,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl for<'source> FnOnce(EquipmentSnapshot<'source, F::Row<'source>>) -> T,
) -> Result<T, CatalogError> {
    let origins = entry.records(archive)?;
    let input = OriginalCatalogInput::new(forge, &origins);
    let (table, coverage) = F::query(forge, &input, selection, cancel)?;
    let source_inventory = origins
        .uses
        .finish_with(|| catalog_query_session::checkpoint(cancel))?;
    catalog_query_session::checkpoint(cancel)?;
    Ok(inspect(EquipmentSnapshot {
        build: archive.build().cloned(),
        availability: table.availability,
        rows: table.rows,
        public_names: Vec::new(),
        game_texts: Vec::new(),
        requested_languages: Vec::new(),
        available_languages: Vec::new(),
        localization_notes: Vec::new(),
        source_inventory,
        coverage,
        dependency_coverage: (),
    }))
}
