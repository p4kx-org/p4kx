// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Owner-scoped visits of canonical Loadout rows.

use std::num::NonZeroUsize;

use p4kx_extraction::{Archive, Build, CancelToken, DataForgeEntry, Guid, SourceInventory};

pub(super) use super::fleet::visit_ship_roots;
use super::read::{LoadoutCoverage, Query, ResolverInputs};
use super::{Loadout, LoadoutDependencyCoverage, LoadoutOwnerKind, LoadoutOwnerSelection, scope};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
    DatasetAvailability, ParsedCatalogQueries,
};
use crate::catalog_query_session::checkpoint;
use crate::loadout::Wanted;
use crate::loadout::alignment::direct::DirectAlignment;
use crate::loadout::resolution;
use crate::texts::{TextSources, Texts};
use crate::{CatalogError, ExportAccountingError, Kind};

#[path = "equipment_loadout_parallel.rs"]
pub(super) mod parallel;
pub use parallel::{visit_loadout_owners_parallel, visit_loadout_owners_parallel_from};

/// One selected owner, its canonical row when emitted, and original dependency evidence.
#[derive(Debug)]
#[non_exhaustive]
pub struct LoadoutOwnerSnapshot {
    /// Physical DataForge Record position.
    pub record_index: u32,
    /// Original GUID, which may have other physical occurrences.
    pub entity_guid: Guid,
    /// The original Ship or Item category.
    pub entity_kind: LoadoutOwnerKind,
    /// The emitted Catalog row, including empty Ships when resolution succeeds.
    pub row: Option<Loadout>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Actual resolver and alignment operations in this owner's dependency scope.
    pub dependencies: LoadoutDependencyCoverage,
}

/// Terminal availability and coverage of the selected original Loadout owners.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct LoadoutVisitSummary {
    /// The original Archive Build, if declared.
    pub build: Option<Build>,
    /// Availability of the original Loadout sources.
    pub availability: DatasetAvailability,
    /// The number of admitted physical owners visited, including failed resolutions.
    pub owner_count: usize,
    /// The number of canonical Loadout rows delivered.
    pub row_count: usize,
    /// Original owner admission and read coverage.
    pub coverage: CatalogRecordCoverage,
    /// Explicit batch indices absent from this DataForge, in ascending order.
    pub missing_record_indices: Vec<u32>,
    /// Number of visited physical owners with incomplete resolver or alignment dependencies.
    ///
    /// Counts each owner once, including owners without a row. An incomplete Archive
    /// with no visited owners yields zero.
    pub owners_with_incomplete_dependencies: usize,
    /// Whether the Archive inventory and all consulted resolver and alignment scopes are complete.
    pub dependencies_complete: bool,
}

impl LoadoutVisitSummary {
    pub(super) fn new(query: &Query<'_>) -> Self {
        Self {
            build: query.archive.build().cloned(),
            availability: DatasetAvailability::Absent,
            owner_count: 0,
            row_count: 0,
            coverage: CatalogRecordCoverage::default(),
            missing_record_indices: Vec::new(),
            owners_with_incomplete_dependencies: 0,
            dependencies_complete: crate::export_archive_health::inventory(query.archive).is_none(),
        }
    }

    pub(super) fn finish_ship_roots(
        &mut self,
        query: &Query<'_>,
        admission: CatalogRecordCoverage,
    ) {
        let reads = &mut self.coverage;
        reads
            .unreadable_headers
            .extend(admission.unreadable_headers);
        reads.unreadable_bodies.extend(admission.unreadable_bodies);
        reads.incomplete_fields.extend(admission.incomplete_fields);
        reads.skipped_leftovers += admission.skipped_leftovers;
        scope::finish_coverage(reads);
        self.availability = query.availability(self.row_count);
    }

    pub(super) fn record_owner(
        &mut self,
        emitted_row: bool,
        dependencies: &LoadoutDependencyCoverage,
    ) {
        self.owner_count += 1;
        self.row_count += usize::from(emitted_row);
        if !dependencies.is_complete() {
            self.owners_with_incomplete_dependencies += 1;
            self.dependencies_complete = false;
        }
    }
}

/// Visits selected original Loadout owners in canonical GUID order with stable ties.
///
/// An admitted owner without a row carries its identity and dependency coverage. Commit staged
/// consumer changes after terminal success and coverage checks.
///
/// # Errors
///
/// Returns input, Archive-change, cancellation or visitor errors.
pub fn visit_loadouts<E: From<CatalogError>>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(&LoadoutOwnerSnapshot) -> Result<(), E>,
) -> Result<LoadoutVisitSummary, E> {
    visit_loadout_owners(
        archive,
        LoadoutOwnerSelection::Records(selection),
        cancel,
        visit,
    )
}

/// Visits resolved Loadout owners selected by root kind or physical Record identity.
/// Commit staged consumer changes after terminal success and coverage checks.
///
/// # Errors
/// Returns input, Archive-change, cancellation or visitor errors.
pub fn visit_loadout_owners<E: From<CatalogError>>(
    archive: &Archive,
    selection: LoadoutOwnerSelection<'_>,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(&LoadoutOwnerSnapshot) -> Result<(), E>,
) -> Result<LoadoutVisitSummary, E> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .visit_loadout_owners(selection, cancel, visit)
}

/// Visits selected Loadout owners using a decoded Entry from the same Archive.
///
/// # Errors
///
/// Returns query or visitor errors, including an origin mismatch for a foreign Entry.
pub fn visit_loadouts_from<E: From<CatalogError>>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(&LoadoutOwnerSnapshot) -> Result<(), E>,
) -> Result<LoadoutVisitSummary, E> {
    visit_loadout_owners_from(
        archive,
        entry,
        LoadoutOwnerSelection::Records(selection),
        cancel,
        visit,
    )
}

/// Visits resolved Loadout owners using a decoded Entry of the same Archive.
///
/// # Errors
/// Returns the errors of `visit_loadout_owners` or an origin mismatch.
pub fn visit_loadout_owners_from<E: From<CatalogError>>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: LoadoutOwnerSelection<'_>,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(&LoadoutOwnerSnapshot) -> Result<(), E>,
) -> Result<LoadoutVisitSummary, E> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .visit_loadout_owners(selection, cancel, visit)
}

impl CatalogQuerySession<'_> {
    /// Visits original Loadout owners from this reusable Archive session.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`visit_loadouts`].
    pub fn visit_loadouts<E: From<CatalogError>>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&LoadoutOwnerSnapshot) -> Result<(), E>,
    ) -> Result<LoadoutVisitSummary, E> {
        self.visit_loadout_owners(LoadoutOwnerSelection::Records(selection), cancel, visit)
    }

    /// Visits selected resolved Loadout owners from this reusable Archive session.
    ///
    /// # Errors
    /// Returns the errors of `visit_loadout_owners`.
    pub fn visit_loadout_owners<E: From<CatalogError>>(
        &self,
        selection: LoadoutOwnerSelection<'_>,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&LoadoutOwnerSnapshot) -> Result<(), E>,
    ) -> Result<LoadoutVisitSummary, E> {
        self.parsed(cancel)?
            .visit_loadout_owners(selection, cancel, visit)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Visits original Loadout owners using this parsed DataForge.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`visit_loadouts`].
    pub fn visit_loadouts<E: From<CatalogError>>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&LoadoutOwnerSnapshot) -> Result<(), E>,
    ) -> Result<LoadoutVisitSummary, E> {
        self.visit_loadout_owners(LoadoutOwnerSelection::Records(selection), cancel, visit)
    }

    /// Visits selected resolved Loadout owners using this parsed DataForge.
    ///
    /// # Errors
    /// Returns the errors of `visit_loadout_owners`.
    pub fn visit_loadout_owners<E: From<CatalogError>>(
        &self,
        selection: LoadoutOwnerSelection<'_>,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&LoadoutOwnerSnapshot) -> Result<(), E>,
    ) -> Result<LoadoutVisitSummary, E> {
        self.visit_loadout_owners_parallel(selection, NonZeroUsize::MIN, cancel, visit)
    }
}

fn visit_owners<E: From<CatalogError>>(
    query: &Query<'_>,
    selection: LoadoutOwnerSelection<'_>,
    window: NonZeroUsize,
    mut visit: impl FnMut(&LoadoutOwnerSnapshot) -> Result<(), E>,
) -> Result<LoadoutVisitSummary, E> {
    with_ordered_roots(query, selection, |inputs, texts, owners, summary| {
        let delivery = parallel::Delivery {
            visit: &mut visit,
            #[cfg(feature = "verification")]
            report: None,
        };
        parallel::deliver(query, inputs, texts, owners, window, summary, delivery)
    })
}

pub(super) fn with_ordered_roots<E: From<CatalogError>>(
    query: &Query<'_>,
    selection: LoadoutOwnerSelection<'_>,
    deliver: impl FnOnce(
        &ResolverInputs<'_>,
        &Texts<'_>,
        &mut dyn Iterator<Item = Wanted>,
        &mut LoadoutVisitSummary,
    ) -> Result<(), E>,
) -> Result<LoadoutVisitSummary, E> {
    with_profiled_roots(
        query,
        selection,
        #[cfg(feature = "verification")]
        None,
        deliver,
    )
}

pub(super) fn with_profiled_roots<E: From<CatalogError>>(
    query: &Query<'_>,
    selection: LoadoutOwnerSelection<'_>,
    #[cfg(feature = "verification")] mode: Option<super::profile::SeedMode>,
    deliver: impl FnOnce(
        &ResolverInputs<'_>,
        &Texts<'_>,
        &mut dyn Iterator<Item = Wanted>,
        &mut LoadoutVisitSummary,
    ) -> Result<(), E>,
) -> Result<LoadoutVisitSummary, E> {
    let mut records = ResolverInputs::visit_record_cache(query.forge);
    #[cfg(feature = "verification")]
    if mode.is_some() {
        let _initial = records.take_read_counts();
    }
    let mut has_seeds = false;
    let seed_item_trees = matches!(
        selection,
        LoadoutOwnerSelection::Records(CatalogRecordSelection::All)
            | LoadoutOwnerSelection::RecordIndices(_)
    );
    #[cfg(feature = "verification")]
    let seed_item_trees = seed_item_trees && mode != Some(super::profile::SeedMode::Disabled);
    let scope::VisitScope {
        owners: scope::Scope { wanted, coverage },
        missing_record_indices,
    } = scope::read_visit(query.forge, selection, query.cancel, |tree| {
        if seed_item_trees {
            has_seeds |= records.try_seed(tree);
        }
    })?;
    let mut summary = LoadoutVisitSummary {
        coverage,
        missing_record_indices,
        ..LoadoutVisitSummary::new(query)
    };
    if !wanted.is_empty() {
        let locale = TextSources::read_languages(query.archive, &[])?;
        let texts = Texts::parse(&locale)?;
        let inputs = match wanted.len() {
            1 if has_seeds => {
                ResolverInputs::new(query.archive, query.forge).with_record_cache(records)
            }
            1 => ResolverInputs::new(query.archive, query.forge),
            _ => ResolverInputs::for_visit(query.archive, query.forge, records, query.cancel)?
                .with_marker_reuse(query.entry.provenance_mode(), selection),
        };
        let mut ordered = resolution::in_catalog_order(wanted.into_iter()).map(|(_, want)| want);
        deliver(&inputs, &texts, &mut ordered, &mut summary)?;
    }
    summary.availability = query.availability(summary.row_count);
    scope::finish_coverage(&mut summary.coverage);
    Ok(summary)
}

fn read_owner(
    query: &Query<'_>,
    inputs: &ResolverInputs<'_>,
    texts: &Texts<'_>,
    want: Wanted,
    coverage: &mut CatalogRecordCoverage,
) -> Result<LoadoutOwnerSnapshot, CatalogError> {
    #[cfg(feature = "verification")]
    let timer = inputs.timings.start();
    let (loadout, source_inventory) = with_resolved_owner(
        query,
        inputs,
        texts,
        want,
        LoadoutCoverage::Strict(coverage),
        |_, _, loadout| Ok(loadout),
    )?;
    #[cfg(feature = "verification")]
    inputs.timings.finish(timer)?;
    Ok(LoadoutOwnerSnapshot {
        record_index: want.record_index,
        entity_guid: want.guid.0,
        entity_kind: want.kind,
        row: loadout.row,
        source_inventory,
        dependencies: loadout.dependencies,
    })
}

pub(super) struct OwnerLoadout {
    pub(super) row: Option<Loadout>,
    pub(super) dependencies: LoadoutDependencyCoverage,
}

pub(super) fn with_resolved_owner<'source, T>(
    query: &Query<'source>,
    inputs: &ResolverInputs<'_>,
    texts: &Texts<'_>,
    want: Wanted,
    coverage: LoadoutCoverage<'_>,
    project: impl FnOnce(
        &OriginalCatalogInput<'_, 'source>,
        &mut DirectAlignment<'_>,
        OwnerLoadout,
    ) -> Result<T, CatalogError>,
) -> Result<(T, SourceInventory), CatalogError> {
    let origins = query.entry.records(query.archive)?;
    let input = OriginalCatalogInput::new(query.forge, &origins);
    let result = project_owner(query, inputs, texts, want, coverage, &input, project)?;
    let source_inventory = origins.uses.finish_with(|| checkpoint(query.cancel))?;
    Ok((result, source_inventory))
}
pub(super) fn project_owner<'source, T>(
    query: &Query<'source>,
    inputs: &ResolverInputs<'_>,
    texts: &Texts<'_>,
    want: Wanted,
    coverage: LoadoutCoverage<'_>,
    input: &OriginalCatalogInput<'_, 'source>,
    project: impl FnOnce(
        &OriginalCatalogInput<'_, 'source>,
        &mut DirectAlignment<'_>,
        OwnerLoadout,
    ) -> Result<T, CatalogError>,
) -> Result<T, CatalogError> {
    let registry = CatalogTextRegistry::default();
    let projection = CatalogProjection::new(texts, input, &registry).for_kind(Kind::Loadouts);
    let mut alignment = inputs.configure_alignment(DirectAlignment::new(&projection, query.cancel));
    let mut row = None;
    let dependencies = query.resolve_prepared_rows(
        input,
        inputs,
        std::iter::once(want),
        coverage,
        &mut alignment,
        |loadout| {
            if row.replace(loadout).is_some() {
                return Err(ExportAccountingError::ConflictingSourceDatum.into());
            }
            Ok(())
        },
    )?;
    project(input, &mut alignment, OwnerLoadout { row, dependencies })
}
