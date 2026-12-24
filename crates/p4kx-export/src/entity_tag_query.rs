// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective access to original tag declarations.

#[path = "tag_declaration_query.rs"]
mod declarations;

pub use declarations::{
    TagDeclarationFamily, TagDeclarationRows, TagDeclarationSnapshot, TagDeclarationValues,
    TagDefinition, TagRoots, with_tag_declarations, with_tag_declarations_from,
};

use p4kx_assembly::ENTITY_TYPE;
use p4kx_extraction::{
    Archive, Build, CancelToken, DataForge, DataForgeEntry, EvidenceStatus, SourceInventory,
};

use super::unlocalized_record_query::plan::Plan;
use super::{
    CatalogLanguageSelection, CatalogRecordCoverage, CatalogRecordSelection, ValueSelection,
    ValuesOnly,
};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_query_session::{CatalogQuerySession, ParsedCatalogQueries, checkpoint};
use crate::catalog_table::{CatalogTable, DatasetAvailability};
use crate::catalog_v3::tag_catalog;
use crate::record_observation::RecordObservation;

pub use crate::catalog_v3::tag_catalog::EntityTags;

/// Selected original Entity tag declarations with physical coverage.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct EntityTagSnapshot<'source> {
    /// The installed Archive Build, when known.
    pub build: Option<Build>,
    /// Availability of the original Entity source family.
    pub availability: DatasetAvailability,
    /// Declarations ordered by GUID then physical Record index.
    pub rows: Vec<EntityTags<'source>>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Unreadable and skipped Records within the requested scope.
    pub coverage: CatalogRecordCoverage,
}

/// Supplies original Entity tag declarations by their physical Record identity.
/// Publish consumer-owned results after this function succeeds.
///
/// # Errors
/// Returns Archive, accounting, source-evidence or cancellation errors.
pub fn with_entity_tags<T>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(EntityTagSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .with_entity_tags(selection, cancel, inspect)
}

/// Supplies original Entity tag declarations from a decoded Archive Entry.
///
/// # Errors
/// Returns query errors or a source-origin mismatch for a foreign Entry.
pub fn with_entity_tags_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(EntityTagSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .with_entity_tags(selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies selected Entity tag declarations through this Archive session.
    ///
    /// # Errors
    /// Returns the errors of [`with_entity_tags`].
    pub fn with_entity_tags<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(EntityTagSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_entity_tags(selection, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies selected Entity tag declarations from the parsed DataForge.
    ///
    /// # Errors
    /// Returns the errors of [`with_entity_tags`].
    pub fn with_entity_tags<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(EntityTagSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            let origins = entry.records(archive)?;
            let (table, coverage) = read(forge, &origins, selection, cancel)?;
            let source_inventory = origins.uses.finish_with(|| checkpoint(cancel))?;
            checkpoint(cancel)?;
            Ok(inspect(EntityTagSnapshot {
                build: archive.build().cloned(),
                availability: table.availability,
                rows: table.rows,
                source_inventory,
                coverage,
            }))
        })
    }
}

/// Physical Entity tag declarations without an assessment of their origins.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct EntityTagValues<'source> {
    /// The installed Archive Build, when known.
    pub build: Option<Build>,
    /// Availability of the Entity family independently of selection.
    pub availability: DatasetAvailability,
    /// Declarations ordered by GUID then physical Record index.
    pub rows: Vec<EntityTags<'source>>,
    /// Physical selection failures and exclusions.
    pub selection: ValueSelection,
    /// Source and dependency checks skipped for this query.
    pub evidence: EvidenceStatus,
}

impl ValuesOnly<'_, '_> {
    /// Supplies Entity tag declarations without field origins or dependency assessment.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_entity_tags<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(EntityTagValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let origins = entry.record_values(archive)?;
            let (table, coverage) = read(forge, &origins, selection, cancel)?;
            checkpoint(cancel)?;
            Ok(inspect(EntityTagValues {
                build: archive.build().cloned(),
                availability: table.availability,
                rows: table.rows,
                selection: ValueSelection::physical(coverage),
                evidence: EvidenceStatus::Unassessed,
            }))
        })
    }
}

fn read<'source>(
    forge: &'source DataForge<'source>,
    origins: &CatalogOrigins,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
) -> Result<(CatalogTable<EntityTags<'source>>, CatalogRecordCoverage), CatalogError> {
    let input = OriginalCatalogInput::new(forge, origins);
    let mut rows = Vec::new();
    let coverage =
        Plan::visit_entities::<CatalogError>(forge, selection, None, cancel, |owner, coverage| {
            checkpoint(cancel)?;
            let admission = RecordObservation::project(&input, &owner.record)?;
            let (row, notes) = tag_catalog::entity(&owner.tree, &input, &admission, cancel)?;
            if input.collects_evidence()
                && notes
                    .iter()
                    .any(|note| note.description().issue.blocks_projection())
            {
                coverage.incomplete_fields.push(owner.record.index());
            }
            rows.push(row);
            Ok(())
        })?;
    rows.sort_unstable_by_key(EntityTags::order_key);
    Ok((CatalogTable::new(forge, &[ENTITY_TYPE], rows), coverage))
}

#[path = "tag_path_query.rs"]
mod paths;
pub use paths::{
    TagPath, TagPathParentHeader, TagPathRow, TagPathSnapshot, TagPathValue, TagPathValues,
    with_tag_paths, with_tag_paths_from,
};
