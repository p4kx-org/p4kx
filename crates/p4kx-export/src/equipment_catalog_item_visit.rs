// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, Assessment, Build, CancelToken, DataForgeEntry, EvidenceMode, EvidenceStatus,
    LocalizationNote, TreeBuilder,
};

use super::batch;
use super::items::{Items, verified_empty_mounts};
use super::owner_visit;
use super::read::{self, Query};
use super::rows::Family;
use crate::build::catalog_queries::unlocalized_record_query::{self, plan};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
    DatasetAvailability, ParsedCatalogQueries, ValueSelection, ValuesOnly,
};
use crate::catalog_query_session::checkpoint;
use crate::default_mount_editability::DefaultMountIndex;
use crate::item::Item;
use crate::item_variant;
use crate::item_variant_survey::Selection;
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

/// Counts and physical read failures from a values-only canonical Item visit.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct ItemValueSummary {
    /// Build identified by the Archive.
    pub build: Option<Build>,
    /// Availability of the authored Item family.
    pub availability: DatasetAvailability,
    /// Number of canonical Item rows supplied to the callback.
    pub row_count: usize,
    /// Diagnostics from parsing the English source used for Item classification.
    pub localization_notes: Vec<LocalizationNote>,
    /// Selection diagnostics independent of field and dependency coverage.
    pub selection: ValueSelection,
    /// Evidence remains unassessed even for an empty selection.
    pub evidence: EvidenceStatus,
}

struct Visited {
    build: Option<Build>,
    availability: DatasetAvailability,
    row_count: usize,
    localization_notes: Vec<LocalizationNote>,
    coverage: CatalogRecordCoverage,
    provenance: Assessment<CatalogProvenance>,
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
        let (summary, ()) = visit_selected(self, selection, cancel, without_fleet, visit)?;
        Ok(summary)
    }
}

impl ValuesOnly<'_, '_> {
    /// Visits canonical Items and their variant decisions without assessing evidence.
    /// Mount counts remain unreadable when a fleet survey would be required.
    ///
    /// # Errors
    /// Returns input, Archive-change, cancellation or visitor errors.
    pub fn visit_items<E: From<CatalogError>>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(u32, &Item<'_>) -> Result<(), E>,
    ) -> Result<ItemValueSummary, E> {
        let (summary, ()) = visit_values(self, selection, cancel, without_fleet, visit)?;
        Ok(summary)
    }
}

fn without_fleet(
    query: &Query<'_>,
    input: &OriginalCatalogInput<'_, '_>,
    has_items: bool,
) -> Result<(Option<DefaultMountIndex>, ()), CatalogError> {
    Ok((verified_empty_mounts(input, has_items, query.cancel)?, ()))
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
    let (mut result, scope) = project(
        parsed,
        EvidenceMode::Checked,
        selection,
        cancel,
        prepare,
        visit,
    )?;
    result.coverage.incomplete_fields.sort_unstable();
    result.coverage.incomplete_fields.dedup();
    let Assessment::Checked(provenance) = result.provenance else {
        return Err(CatalogError::from(ExportAccountingError::MissingFieldInspection).into());
    };
    Ok((
        ItemVisitSummary {
            build: result.build,
            availability: result.availability,
            row_count: result.row_count,
            localization_notes: result.localization_notes,
            coverage: result.coverage,
            provenance,
        },
        scope,
    ))
}

pub(super) fn visit_values<T, E: From<CatalogError>>(
    values: &ValuesOnly<'_, '_>,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    prepare: PrepareMounts<T>,
    visit: impl FnMut(u32, &Item<'_>) -> Result<(), E>,
) -> Result<(ItemValueSummary, T), E> {
    let (result, scope) = project(
        values.parsed,
        EvidenceMode::ValuesOnly,
        selection,
        cancel,
        prepare,
        visit,
    )?;
    Ok((
        ItemValueSummary {
            build: result.build,
            availability: result.availability,
            row_count: result.row_count,
            localization_notes: result.localization_notes,
            selection: ValueSelection::physical(result.coverage),
            evidence: EvidenceStatus::Unassessed,
        },
        scope,
    ))
}

fn project<T, E: From<CatalogError>>(
    parsed: &ParsedCatalogQueries<'_>,
    mode: EvidenceMode,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    prepare: PrepareMounts<T>,
    visit: impl FnMut(u32, &Item<'_>) -> Result<(), E>,
) -> Result<(Visited, T), E> {
    parsed.project_fallible(cancel, |archive, entry, forge| {
        let query = Query {
            archive,
            entry,
            forge,
            selection,
            languages: &[],
            cancel,
        };
        visit_query(&query, mode, prepare, visit)
    })
}

fn item_registry<'source>(mode: EvidenceMode) -> CatalogTextRegistry<'source> {
    match mode {
        EvidenceMode::Checked => CatalogTextRegistry::default(),
        EvidenceMode::ValuesOnly => CatalogTextRegistry::identifiers_only(),
    }
}

fn visit_query<T, E: From<CatalogError>>(
    query: &Query<'_>,
    mode: EvidenceMode,
    prepare: PrepareMounts<T>,
    mut visit: impl FnMut(u32, &Item<'_>) -> Result<(), E>,
) -> Result<(Visited, T), E> {
    let (plan, selection) = variant_selection(query)?;
    let localized = query.localization(Family::Items, !selection.is_empty(), &[])?;
    let texts = localized.parse()?;
    let origins = batch::origins(mode, query.archive, query.entry, localized.sources())?;
    let input = OriginalCatalogInput::new(query.forge, &origins);
    let (mut mounts, scope) = prepare(query, &input, !selection.is_empty())?;
    let mut variants = selection.prepare(&input, query.cancel)?;
    let sets = mode.assess(|| variants.sets())?;
    let options = query.read_options(Family::Items, None)?;
    let mut row_count = 0_usize;
    let coverage = plan.visit::<E>(query.cancel, |owner, coverage| {
        let registry = item_registry(mode);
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
            if input.collects_evidence() && !row.variant_of().origin().source_set_complete() {
                coverage.incomplete_fields.push(index);
            }
            checkpoint(query.cancel)?;
            visit(index, &row)?;
            row_count = row_count
                .checked_add(1)
                .ok_or_else(owner_visit::counter_overflow)?;
        }
        Ok(())
    })?;
    let provenance = sets.try_map(|sets| -> Result<_, CatalogError> {
        let inventory = origins.uses.finish_with(|| checkpoint(query.cancel))?;
        Ok(CatalogProvenance::new(inventory).with_variant_source_use_sets(sets))
    })?;
    checkpoint(query.cancel)?;
    let summary = Visited {
        build: query.archive.build().cloned(),
        availability: Family::Items.availability(query.forge, row_count),
        row_count,
        localization_notes: texts.into_notes(),
        coverage,
        provenance,
    };
    Ok((summary, scope))
}

fn variant_selection<'source>(
    query: &Query<'source>,
) -> Result<(plan::OrderedOwnerPlan<'source>, Selection<'source>), CatalogError> {
    let plan = plan::OrderedOwnerPlan::select(
        query.forge,
        query.selection,
        query.cancel,
        |record, coverage| unlocalized_record_query::selected(record, Kind::Items, coverage),
    )?;
    let mut selection = Selection::default();
    let mut coverage = CatalogRecordCoverage::default();
    let mut trees = TreeBuilder::new();
    for record in plan.records() {
        checkpoint(query.cancel)?;
        if let Some(owner) = plan::read_owner(&mut trees, record, &mut coverage)? {
            selection.include(record.index(), item_variant::component_key(&owner.tree));
        }
    }
    Ok((plan, selection))
}
