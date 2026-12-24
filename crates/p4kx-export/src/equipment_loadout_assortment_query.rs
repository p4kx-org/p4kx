// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, Build, CancelToken, DataForge, DataForgeEntry, SourceInventory};

use super::super::unlocalized_record_query;
use super::super::unlocalized_record_query::plan::Plan;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogRecordCoverage, CatalogRecordSelection, OwnedRecordValues,
    ValuesOnly,
};
use crate::catalog_query_session::{
    CatalogQuerySession, CatalogQuerySource, ParsedCatalogQueries, checkpoint,
};
use crate::catalog_table::DatasetAvailability;
use crate::catalog_v3::loadout_assortment_definition;
use crate::catalog_v3::prepared_definition::PreparedDefinition;
use crate::record_observation::RecordObservation;
use crate::{CatalogError, Kind};

pub use crate::catalog_v3::loadout_assortment_definition::{
    LoadoutAssortmentDefinition, LoadoutAssortmentGroup,
};

/// Original assortment rows and the evidence of their selected physical Records.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct LoadoutAssortmentSnapshot<'source> {
    /// The source Archive Build, when known.
    pub build: Option<Build>,
    /// Availability of the original Record family.
    pub availability: DatasetAvailability,
    /// Original assortment rows ordered by GUID and physical Record index.
    pub rows: Vec<LoadoutAssortmentDefinition<'source>>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Read and projection failures within the requested scope.
    pub coverage: CatalogRecordCoverage,
}

/// Supplies authored assortment alternatives without choosing or resolving an equipment set.
///
/// # Errors
/// Returns Archive, source-evidence, accounting or cancellation errors.
pub fn with_loadout_assortments<T>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(LoadoutAssortmentSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .with_loadout_assortments(selection, cancel, inspect)
}

/// Supplies authored assortment alternatives from an already decoded Archive Entry.
///
/// # Errors
/// Returns query errors or a source-origin mismatch for a foreign Entry.
pub fn with_loadout_assortments_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(LoadoutAssortmentSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .with_loadout_assortments(selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies authored assortment alternatives through this Archive session.
    ///
    /// # Errors
    /// Returns the errors of [`with_loadout_assortments`].
    pub fn with_loadout_assortments<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(LoadoutAssortmentSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_loadout_assortments(selection, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies authored assortment alternatives from the parsed DataForge.
    ///
    /// # Errors
    /// Returns the errors of [`with_loadout_assortments`].
    pub fn with_loadout_assortments<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(LoadoutAssortmentSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            project(archive, entry, forge, selection, cancel, inspect)
        })
    }
}

impl ValuesOnly<'_, '_> {
    /// Supplies authored alternatives without assessing field origins or completeness.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn with_loadout_assortments<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(OwnedRecordValues<LoadoutAssortmentDefinition<'_>>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let values = unlocalized_record_query::read_values(
                archive,
                entry,
                forge,
                Kind::LoadoutAssortments,
                selection,
                cancel,
                |tree, input, admission| {
                    let read = loadout_assortment_definition::read(tree, input, admission, cancel)?;
                    Ok(read.value.into_definition())
                },
            )?;
            Ok(inspect(values))
        })
    }
}

fn project<T>(
    archive: &Archive,
    entry: CatalogQuerySource<'_>,
    forge: &DataForge<'_>,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(LoadoutAssortmentSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    let Plan {
        owners,
        mut coverage,
    } = Plan::read(forge, Kind::LoadoutAssortments, selection, cancel, None)?;
    let origins = entry.records(archive)?;
    let input = OriginalCatalogInput::new(forge, &origins);
    let availability = if owners.is_empty() {
        DatasetAvailability::from_source_declarations(forge, |name| {
            name == loadout_assortment_definition::SOURCE_TYPE
        })
    } else {
        DatasetAvailability::Available
    };
    let mut rows = Vec::new();
    for owner in owners {
        checkpoint(cancel)?;
        let admission = RecordObservation::capture(&input, &owner.record)?;
        let read = loadout_assortment_definition::read(&owner.tree, &input, &admission, cancel)?;
        if read.blocks_projection() {
            coverage.incomplete_fields.push(owner.record.index());
        }
        rows.push(read.value);
    }
    loadout_assortment_definition::order(&mut rows);
    let rows = rows
        .into_iter()
        .map(PreparedDefinition::into_definition)
        .collect();
    let source_inventory = origins.uses.finish_with(|| checkpoint(cancel))?;
    checkpoint(cancel)?;
    Ok(inspect(LoadoutAssortmentSnapshot {
        build: archive.build().cloned(),
        availability,
        rows,
        source_inventory,
        coverage,
    }))
}
