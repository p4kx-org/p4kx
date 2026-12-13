// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, Build, CancelToken, DataForgeEntry, LocalizationNote, TreeBuilder};

use super::items::{Items, verified_empty_mounts};
use super::read::{self, Query};
use super::rows::Family;
use crate::build::catalog_queries::unlocalized_record_query::{self, plan};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
    DatasetAvailability, ParsedCatalogQueries,
};
use crate::catalog_query_session::checkpoint;
use crate::default_mount_editability::DefaultMountIndex;
use crate::item::Item;
use crate::item_variant;
use crate::item_variant_survey::Selection;
use crate::texts::Texts;
use crate::{CatalogError, CatalogProvenance, ExportAccountingError, Kind};

/// Build, source coverage and marker metadata of a completed canonical Item visit.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct ItemVisitSummary {
    /// Build identified by the Archive.
    pub build: Option<Build>,
    /// Availability of the authored Item family.
    pub availability: DatasetAvailability,
    /// Number of canonical Item rows supplied to the callback.
    pub row_count: usize,
    /// Diagnostics from parsing the English source used for Item classification.
    pub localization_notes: Vec<LocalizationNote>,
    /// Physical records with unreadable headers, bodies or fields.
    pub coverage: CatalogRecordCoverage,
    /// Empty physical source inventory and evidence sets of the public marker visit.
    pub provenance: CatalogProvenance,
}

/// Visits selected physical Items in GUID and Record index order.
///
/// Mount counts are unreadable while a vehicle fleet remains unsurveyed.
/// Stage callback results until the visit succeeds and its coverage has been checked.
///
/// # Errors
/// Returns input, source-evidence, cancellation or visitor errors.
pub fn visit_items<E: From<CatalogError>>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(u32, &Item<'_>) -> Result<(), E>,
) -> Result<ItemVisitSummary, E> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .visit_items(selection, cancel, visit)
}

/// Visits canonical Items using a decoded Entry of the supplied Archive.
///
/// # Errors
/// Returns the errors of [`visit_items`] or a source-origin mismatch.
pub fn visit_items_from<E: From<CatalogError>>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(u32, &Item<'_>) -> Result<(), E>,
) -> Result<ItemVisitSummary, E> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .visit_items(selection, cancel, visit)
}

impl CatalogQuerySession<'_> {
    /// Visits selected canonical Items while reusing this session's decoded Entry.
    ///
    /// # Errors
    /// Returns the errors of [`visit_items`].
    pub fn visit_items<E: From<CatalogError>>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(u32, &Item<'_>) -> Result<(), E>,
    ) -> Result<ItemVisitSummary, E> {
        self.parsed(cancel)?.visit_items(selection, cancel, visit)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Visits selected canonical Items and their variant decisions using this parsed DataForge.
    ///
    /// # Errors
    /// Returns the errors of [`visit_items`].
    pub fn visit_items<E: From<CatalogError>>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(u32, &Item<'_>) -> Result<(), E>,
    ) -> Result<ItemVisitSummary, E> {
        let (summary, ()) = visit_selected(
            self,
            selection,
            cancel,
            |query, input, has_items| {
                Ok((verified_empty_mounts(input, has_items, query.cancel)?, ()))
            },
            visit,
        )?;
        Ok(summary)
    }
}

type PrepareMounts<T> = for<'source> fn(
    &Query<'source>,
    &OriginalCatalogInput<'_, 'source>,
    bool,
) -> Result<(Option<DefaultMountIndex>, T), CatalogError>;

pub(super) fn visit_selected<T, E: From<CatalogError>>(
    parsed: &ParsedCatalogQueries<'_>,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    prepare: PrepareMounts<T>,
    visit: impl FnMut(u32, &Item<'_>) -> Result<(), E>,
) -> Result<(ItemVisitSummary, T), E> {
    parsed.project_fallible(cancel, |archive, entry, forge| {
        let query = Query {
            archive,
            entry,
            forge,
            selection,
            languages: &[],
            cancel,
        };
        visit_query(&query, prepare, visit)
    })
}

fn visit_query<T, E: From<CatalogError>>(
    query: &Query<'_>,
    prepare: PrepareMounts<T>,
    mut visit: impl FnMut(u32, &Item<'_>) -> Result<(), E>,
) -> Result<(ItemVisitSummary, T), E> {
    let plan = plan::OrderedOwnerPlan::select(
        query.forge,
        query.selection,
        query.cancel,
        |record, coverage| unlocalized_record_query::selected(record, Kind::Items, coverage),
    )?;
    let selection = variant_selection(&plan, query.cancel)?;
    let sources = query.text_sources(Family::Items, !selection.is_empty(), &[])?;
    let texts = Texts::parse(&sources)?;
    let origins = query.entry.with_texts(query.archive, &sources)?;
    let input = OriginalCatalogInput::new(query.forge, &origins);
    let (mut mounts, scope) = prepare(query, &input, !selection.is_empty())?;
    let mut variants = selection.prepare(&input, query.cancel)?;
    let sets = variants.sets()?;
    let options = query.read_options(Family::Items, None)?;
    let mut row_count = 0_usize;
    let mut coverage = plan.visit::<E>(query.cancel, |owner, coverage| {
        let registry = CatalogTextRegistry::default();
        let projection = CatalogProjection::new(&texts, &input, &registry).for_kind(Kind::Items);
        let mut rows = read::project_owner::<Items>(
            query.forge,
            &owner,
            &projection,
            &options,
            coverage,
            query.cancel,
        )?;
        if let Some(mounts) = &mut mounts {
            crate::item::attach_default_mounts(&mut rows, mounts, &origins.uses, query.cancel)?;
        }
        let index = owner.record.index();
        for mut row in rows {
            variants.apply(&mut row)?;
            if !row.variant_of().origin().source_set_complete() {
                coverage.incomplete_fields.push(index);
            }
            checkpoint(query.cancel)?;
            visit(index, &row)?;
            row_count = row_count
                .checked_add(1)
                .ok_or(ExportAccountingError::CounterOverflow)
                .map_err(CatalogError::from)?;
        }
        Ok(())
    })?;
    coverage.incomplete_fields.sort_unstable();
    coverage.incomplete_fields.dedup();
    let inventory = origins.uses.finish_with(|| checkpoint(query.cancel))?;
    checkpoint(query.cancel)?;
    let summary = ItemVisitSummary {
        build: query.archive.build().cloned(),
        availability: Family::Items.availability(query.forge, row_count),
        row_count,
        localization_notes: texts.notes().to_vec(),
        coverage,
        provenance: CatalogProvenance::new(inventory).with_variant_source_use_sets(sets),
    };
    Ok((summary, scope))
}

fn variant_selection<'source>(
    plan: &plan::OrderedOwnerPlan<'source>,
    cancel: Option<&CancelToken>,
) -> Result<Selection<'source>, CatalogError> {
    let mut selection = Selection::default();
    let mut coverage = CatalogRecordCoverage::default();
    let mut trees = TreeBuilder::new();
    for record in plan.records() {
        checkpoint(cancel)?;
        if let Some(owner) = plan::read_owner(&mut trees, record, &mut coverage)? {
            selection.include(record.index(), item_variant::component_key(&owner.tree));
        }
    }
    Ok(selection)
}
