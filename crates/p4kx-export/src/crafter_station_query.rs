// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, Build, CancelToken, DataForge, DataForgeEntry, SourceInventory};

use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_queries::unlocalized_record_query::plan::{self, Owner, Plan};
use crate::catalog_queries::unlocalized_record_query::record_family;
use crate::catalog_queries::values_only::Batch;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogRecordCoverage, CatalogRecordSelection,
};
use crate::catalog_query_session::{self, CatalogQuerySession};
use crate::catalog_table::DatasetAvailability;
use crate::catalog_v3::industry_modules::crafter_definition;
use crate::record_observation::RecordObservation;

pub use crafter_definition::{
    CrafterAttachment, CrafterAttachmentDefinition, CrafterCategoryRule, CrafterCategoryRuleKind,
    CrafterComponent, CrafterDefinition, CrafterModifier, CrafterModifierKind, CrafterModifierType,
    CrafterQueue,
};

/// Selected original crafting stations and their physical source evidence.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct CrafterSnapshot<'source> {
    /// The original Archive Build, when known.
    pub build: Option<Build>,
    /// Availability of the original component family.
    pub availability: DatasetAvailability,
    /// Selected stations ordered by GUID and physical Record index.
    pub rows: Vec<CrafterDefinition<'source>>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Unreadable, incomplete and skipped Records in this selection.
    pub coverage: CatalogRecordCoverage,
}

/// Supplies selected crafting stations from an Archive.
/// Publish consumer-owned results after this function succeeds.
///
/// # Errors
/// Returns input, source-evidence, Archive-change or cancellation errors.
pub fn with_crafters<T>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(CrafterSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .with_crafters(selection, cancel, inspect)
}

/// Supplies crafting stations through an already decoded Entry of this Archive.
///
/// # Errors
/// Returns query errors or a source-origin mismatch for a foreign Entry.
pub fn with_crafters_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(CrafterSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .with_crafters(selection, cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies selected original crafting stations through this session.
    ///
    /// # Errors
    /// Returns the errors of `with_crafters`.
    pub fn with_crafters<T>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(CrafterSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_crafters(selection, cancel, inspect)
    }
}

record_family!(with_crafters, CrafterSnapshot, CrafterDefinition, project);

fn project<'source>(
    forge: &'source DataForge<'source>,
    origins: &CatalogOrigins,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
) -> Result<Batch<'source, CrafterDefinition<'source>>, CatalogError> {
    let input = OriginalCatalogInput::new(forge, origins);
    let mut rows = Vec::new();
    let coverage = Plan::visit_with::<CatalogError>(
        forge,
        selection,
        cancel,
        None,
        plan::crafter_admission(forge, cancel)?,
        |owner, coverage| {
            catalog_query_session::checkpoint(cancel)?;
            if let Some(row) = read_station(&owner, &input, cancel, coverage)? {
                rows.push(row);
            }
            Ok(())
        },
    )?;
    crafter_definition::order(&mut rows);
    Ok(Batch::unlocalized(
        crafter_definition::table(forge, rows),
        coverage,
        (),
    ))
}

pub(in crate::build::catalog_queries) fn read_station<'source>(
    owner: &Owner<'source>,
    input: &OriginalCatalogInput<'_, 'source>,
    cancel: Option<&CancelToken>,
    coverage: &mut CatalogRecordCoverage,
) -> Result<Option<crafter_definition::PreparedCrafter<'source>>, CatalogError> {
    let admission = RecordObservation::project(input, &owner.record)?;
    let Some((row, notes)) = crafter_definition::prepare(&owner.tree, input, &admission, cancel)?
    else {
        if !input.collects_evidence() {
            return Ok(None);
        }
        let uncertain = match owner.tree.field(crate::scan::CRAFTER_FIELD) {
            Some(p4kx_extraction::Value::Array(slots)) => slots
                .iter()
                .any(|slot| matches!(slot, p4kx_extraction::Value::Error(_))),
            None | Some(p4kx_extraction::Value::Null) => false,
            Some(_) => true,
        };
        if uncertain {
            coverage.incomplete_fields.push(owner.record.index());
        }
        return Ok(None);
    };
    if input.collects_evidence()
        && (crafter_definition::selection_incomplete(&row)
            || notes
                .iter()
                .any(|note| note.description().issue.blocks_projection()))
    {
        coverage.incomplete_fields.push(owner.record.index());
    }
    Ok(Some(row))
}
