// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, Build, CancelToken, DataForge, DataForgeEntry, EvidenceStatus, SourceInventory,
    TAG_DATABASE_TYPE, TAG_TYPE,
};

use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_queries::unlocalized_record_query::plan::Plan;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogRecordCoverage, CatalogRecordSelection, ValueSelection,
    ValuesOnly,
};
use crate::catalog_query_session::{CatalogQuerySession, ParsedCatalogQueries, checkpoint};
use crate::catalog_table::{CatalogTable, DatasetAvailability};
use crate::catalog_v3::tag_catalog::{self, Declaration};
use crate::record_observation::RecordObservation;

pub use crate::catalog_v3::tag_catalog::{TagDefinition, TagRoots};

/// Selects the original Record family used for tag declarations.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum TagDeclarationFamily {
    /// Includes physical Tag and `TagDatabase` Records.
    All,
    /// Includes the physical Tag definitions.
    Definitions,
    /// Includes the original `TagDatabase` root arrays.
    Roots,
}

impl TagDeclarationFamily {
    fn includes(self, source_type: &str) -> bool {
        matches!(
            (self, source_type),
            (Self::All | Self::Definitions, TAG_TYPE)
                | (Self::All | Self::Roots, TAG_DATABASE_TYPE)
        )
    }

    fn table<Row>(
        self,
        forge: &DataForge<'_>,
        source_type: &str,
        rows: Vec<Row>,
    ) -> Option<TagDeclarationRows<Row>> {
        self.includes(source_type).then(|| {
            let table = CatalogTable::new(forge, &[source_type], rows);
            TagDeclarationRows {
                availability: table.availability,
                rows: table.rows,
            }
        })
    }
}

/// Selected rows of one authored tag family.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct TagDeclarationRows<Row> {
    /// Availability of the source family independently of the selected owner.
    pub availability: DatasetAvailability,
    /// Selected rows in canonical Catalog order.
    pub rows: Vec<Row>,
}

/// Selected tag definitions and root arrays backed by one original DataForge Entry.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct TagDeclarationSnapshot<'source> {
    /// The installed Archive Build, when known.
    pub build: Option<Build>,
    /// Physical Tag definitions when requested, ordered by GUID and Record index.
    pub definitions: Option<TagDeclarationRows<TagDefinition<'source>>>,
    /// `TagDatabase` root arrays when requested, ordered by physical Record index.
    pub roots: Option<TagDeclarationRows<TagRoots<'source>>>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Unreadable and incomplete original Records within the requested scope.
    pub coverage: CatalogRecordCoverage,
}

/// Supplies selected Tag or `TagDatabase` declarations using their physical Record identity.
/// Publish consumer-owned results after the query succeeds.
///
/// # Errors
/// Returns Archive, source-evidence or cancellation errors.
pub fn with_tag_declarations<T>(
    archive: &Archive,
    family: TagDeclarationFamily,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(TagDeclarationSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .with_tag_declarations(family, selection, cancel, inspect)
}

/// Supplies selected tag declarations from this Archive's decoded DataForge Entry.
///
/// # Errors
/// Returns query errors or a source-origin mismatch for a foreign Entry.
pub fn with_tag_declarations_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    family: TagDeclarationFamily,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(TagDeclarationSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .with_tag_declarations(family, selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies selected tag declarations through this Archive session.
    ///
    /// # Errors
    /// Returns the errors of [`with_tag_declarations`].
    pub fn with_tag_declarations<T>(
        &self,
        family: TagDeclarationFamily,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(TagDeclarationSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_tag_declarations(family, selection, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies selected tag declarations from the already parsed DataForge.
    ///
    /// # Errors
    /// Returns the errors of [`with_tag_declarations`].
    pub fn with_tag_declarations<T>(
        &self,
        family: TagDeclarationFamily,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(TagDeclarationSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            let origins = entry.records(archive)?;
            let batch = read(forge, &origins, family, selection, cancel)?;
            let source_inventory = origins.uses.finish_with(|| checkpoint(cancel))?;
            checkpoint(cancel)?;
            Ok(inspect(TagDeclarationSnapshot {
                build: archive.build().cloned(),
                definitions: batch.definitions,
                roots: batch.roots,
                source_inventory,
                coverage: batch.coverage,
            }))
        })
    }
}

/// Selected Tag definitions and root arrays without an assessment of their origins.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct TagDeclarationValues<'source> {
    /// The installed Archive Build, when known.
    pub build: Option<Build>,
    /// Requested Tag definitions in GUID and physical Record order.
    pub definitions: Option<TagDeclarationRows<TagDefinition<'source>>>,
    /// Requested `TagDatabase` root arrays in physical Record order.
    pub roots: Option<TagDeclarationRows<TagRoots<'source>>>,
    /// Physical selection failures and exclusions.
    pub selection: ValueSelection,
    /// Source and dependency checks skipped for this query.
    pub evidence: EvidenceStatus,
}

impl ValuesOnly<'_, '_> {
    /// Supplies authored tag declarations without field origins or dependency assessment.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_tag_declarations<T>(
        &self,
        family: TagDeclarationFamily,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(TagDeclarationValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let origins = entry.record_values(archive)?;
            let batch = read(forge, &origins, family, selection, cancel)?;
            checkpoint(cancel)?;
            Ok(inspect(TagDeclarationValues {
                build: archive.build().cloned(),
                definitions: batch.definitions,
                roots: batch.roots,
                selection: ValueSelection::physical(batch.coverage),
                evidence: EvidenceStatus::Unassessed,
            }))
        })
    }
}

struct Batch<'source> {
    definitions: Option<TagDeclarationRows<TagDefinition<'source>>>,
    roots: Option<TagDeclarationRows<TagRoots<'source>>>,
    coverage: CatalogRecordCoverage,
}

fn read<'source>(
    forge: &'source DataForge<'source>,
    origins: &CatalogOrigins,
    family: TagDeclarationFamily,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
) -> Result<Batch<'source>, CatalogError> {
    let input = OriginalCatalogInput::new(forge, origins);
    let mut definitions = Vec::new();
    let mut roots = Vec::new();
    let coverage = Plan::visit_with::<CatalogError>(
        forge,
        selection,
        cancel,
        None,
        |record, _, coverage| {
            let Ok(source_type) = record.type_name() else {
                coverage.unreadable_headers.push(record.index());
                return Ok(false);
            };
            Ok(family.includes(source_type))
        },
        |owner, coverage| {
            checkpoint(cancel)?;
            let admission = RecordObservation::project(&input, &owner.record)?;
            let result =
                tag_catalog::read_declaration(&owner.tree, &input, &admission, None, cancel)?;
            if input.collects_evidence()
                && result
                    .notes
                    .iter()
                    .any(|note| note.description().issue.blocks_projection())
            {
                coverage.incomplete_fields.push(owner.record.index());
            }
            match result.row {
                Declaration::Definition(row) => definitions.push(row),
                Declaration::Roots(row) => roots.push(row),
            }
            Ok(())
        },
    )?;
    definitions.sort_unstable_by_key(TagDefinition::order_key);
    roots.sort_unstable_by_key(TagRoots::order_key);
    Ok(Batch {
        definitions: family.table(forge, TAG_TYPE, definitions),
        roots: family.table(forge, TAG_DATABASE_TYPE, roots),
        coverage,
    })
}
