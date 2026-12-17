// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::Entities;
use p4kx_extraction::{Archive, Build, CancelToken, DataForge, DataForgeEntry, SourceInventory};

use super::EquipmentDependencyCoverage;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_projections::weapon_reload;
use crate::catalog_queries::unlocalized_record_query::{self, plan::OrderedOwnerPlan};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
    DatasetAvailability, ParsedCatalogQueries,
};
use crate::catalog_query_session::{CatalogQuerySource, checkpoint};
use crate::catalog_v3::catalog_item_components::definition_read;
use crate::catalog_v3::catalog_item_components::item_definition::DefinitionFields;
use crate::record_observation::RecordObservation;
use crate::texts::{TextSources, Texts};
use crate::{CatalogError, ExportAccountingError, Kind};

pub use crate::catalog_projections::weapon_reload::{
    Playback as WeaponAnimationPlayback, TagEvidence as WeaponAnimationTagEvidence,
    TagMatch as WeaponAnimationTagMatch, WeaponAnimationGraphCoverage,
    WeaponPlayerAnimationCandidate,
};

/// Scoped original animation candidates with owner and reached source coverage.
#[derive(Debug)]
#[non_exhaustive]
pub struct WeaponAnimationSnapshot<'archive> {
    /// Exact Build identified when the Archive was opened, if available.
    pub build: Option<&'archive Build>,
    /// Availability of the reached Player database for the selected Item.
    pub availability: DatasetAvailability,
    /// The canonical candidates for this Item in original order.
    pub rows: Vec<WeaponPlayerAnimationCandidate>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Coverage of the selected Item Record and its authored fields.
    pub coverage: CatalogRecordCoverage,
    /// Coverage of the reached Player graph and selectors.
    pub graph_coverage: WeaponAnimationGraphCoverage,
    /// Observed failures of required Archive Entry operations.
    pub dependency_coverage: EquipmentDependencyCoverage,
}

/// Coverage and sources of a completed animation candidate visit.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct WeaponAnimationVisitSummary {
    /// Build identified when the Archive was opened.
    pub build: Option<Build>,
    /// Availability of the reached Player databases for this selection.
    pub availability: DatasetAvailability,
    /// Number of emitted rows.
    pub row_count: usize,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Source Record coverage of the selected physical Items.
    pub coverage: CatalogRecordCoverage,
    /// Coverage of reached Player graph and selectors.
    pub graph_coverage: WeaponAnimationGraphCoverage,
    /// Observed failures of required Archive Entry operations.
    pub dependency_coverage: EquipmentDependencyCoverage,
}

/// Supplies authored Player animation candidates for one physical Item.
///
/// # Errors
/// Returns input, source-evidence, Archive-change or cancellation errors.
pub fn with_weapon_animation_candidates<T>(
    archive: &Archive,
    record_index: u32,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(WeaponAnimationSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .with_weapon_animation_candidates(record_index, cancel, inspect)
}

/// Supplies the same scoped candidates using an original decoded Archive Entry.
///
/// # Errors
/// Returns query errors or an origin mismatch for a foreign Entry.
pub fn with_weapon_animation_candidates_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    record_index: u32,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(WeaponAnimationSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .with_weapon_animation_candidates(record_index, cancel, inspect)
}

/// Streams the canonical candidates for selected physical Items.
/// Stage callback results until the visit succeeds and its coverage has been checked.
///
/// # Errors
/// Returns input, source-evidence, Archive-change, cancellation or visitor errors.
pub fn visit_weapon_animation_candidates<E: From<CatalogError>>(
    archive: &Archive,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(&WeaponPlayerAnimationCandidate) -> Result<(), E>,
) -> Result<WeaponAnimationVisitSummary, E> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .visit_weapon_animation_candidates(selection, cancel, visit)
}

/// Streams candidates using the original decoded Entry of the supplied Archive.
///
/// # Errors
/// Returns the errors of [`visit_weapon_animation_candidates`] or a foreign Entry error.
pub fn visit_weapon_animation_candidates_from<E: From<CatalogError>>(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(&WeaponPlayerAnimationCandidate) -> Result<(), E>,
) -> Result<WeaponAnimationVisitSummary, E> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .visit_weapon_animation_candidates(selection, cancel, visit)
}

impl CatalogQuerySession<'_> {
    /// Streams candidates in Catalog order using this Archive session.
    ///
    /// # Errors
    /// Returns the errors of [`visit_weapon_animation_candidates`].
    pub fn visit_weapon_animation_candidates<E: From<CatalogError>>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&WeaponPlayerAnimationCandidate) -> Result<(), E>,
    ) -> Result<WeaponAnimationVisitSummary, E> {
        self.parsed(cancel)?
            .visit_weapon_animation_candidates(selection, cancel, visit)
    }

    /// Supplies the selected Item's candidates through this Archive session.
    ///
    /// # Errors
    /// Returns input, source-evidence, Archive-change or cancellation errors.
    pub fn with_weapon_animation_candidates<T>(
        &self,
        record_index: u32,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(WeaponAnimationSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_weapon_animation_candidates(record_index, cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies the selected Item's candidates through the parsed DataForge view.
    ///
    /// # Errors
    /// Returns input, source-evidence, Archive-change or cancellation errors.
    pub fn with_weapon_animation_candidates<T>(
        &self,
        record_index: u32,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(WeaponAnimationSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            let mut rows = Vec::new();
            let summary = visit_selected(
                archive,
                entry,
                forge,
                CatalogRecordSelection::RecordIndex(record_index),
                cancel,
                |row| {
                    rows.push(row);
                    Ok::<_, CatalogError>(())
                },
            )?;
            Ok(inspect(WeaponAnimationSnapshot {
                build: archive.build(),
                availability: summary.availability,
                rows,
                source_inventory: summary.source_inventory,
                coverage: summary.coverage,
                graph_coverage: summary.graph_coverage,
                dependency_coverage: summary.dependency_coverage,
            }))
        })
    }

    /// Streams candidates in Catalog order using this parsed DataForge view.
    ///
    /// # Errors
    /// Returns the errors of [`visit_weapon_animation_candidates`].
    pub fn visit_weapon_animation_candidates<E: From<CatalogError>>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        mut visit: impl FnMut(&WeaponPlayerAnimationCandidate) -> Result<(), E>,
    ) -> Result<WeaponAnimationVisitSummary, E> {
        self.project_fallible(cancel, |archive, entry, forge| {
            visit_selected(archive, entry, forge, selection, cancel, |row| visit(&row))
        })
    }
}

fn visit_selected<E: From<CatalogError>>(
    archive: &Archive,
    entry: CatalogQuerySource<'_>,
    forge: &DataForge<'_>,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
    mut visit: impl FnMut(WeaponPlayerAnimationCandidate) -> Result<(), E>,
) -> Result<WeaponAnimationVisitSummary, E> {
    let plan = OrderedOwnerPlan::select(forge, selection, cancel, |record, coverage| {
        unlocalized_record_query::selected(record, Kind::Items, coverage)
    })?;
    let origins = entry.records(archive)?;
    let input = OriginalCatalogInput::new(forge, &origins);
    let locale_sources = TextSources::read_languages(archive, &[])?;
    let texts = Texts::parse(&locale_sources)?;
    let mut attachments = Vec::new();
    let mut coverage = plan.visit::<E>(cancel, |owner, coverage| {
        let registry = CatalogTextRegistry::default();
        let projection = CatalogProjection::new(&texts, &input, &registry).for_kind(Kind::Items);
        let admission = RecordObservation::capture(&input, &owner.record)?;
        let read = definition_read::read(
            &owner.tree,
            &projection,
            &admission,
            DefinitionFields::Presentation,
            cancel,
        )?;
        if read.blocks_projection() {
            coverage.incomplete_fields.push(owner.record.index());
        }
        attachments.extend(read.value.weapon_attachments());
        Ok(())
    })?;
    coverage.incomplete_fields.sort_unstable();
    let players = if attachments.is_empty() {
        Vec::new()
    } else {
        Entities::records_of_class(forge, "Player")
    };
    checkpoint(cancel)?;
    let mut row_count = 0_usize;
    let projected =
        weapon_reload::project(archive, &players, &input, &attachments, cancel, |row| {
            checkpoint(cancel)?;
            visit(row)?;
            row_count = row_count
                .checked_add(1)
                .ok_or(ExportAccountingError::CounterOverflow)
                .map_err(CatalogError::from)?;
            Ok::<_, E>(())
        })?;
    let mut dependency_coverage = EquipmentDependencyCoverage::default();
    dependency_coverage.finish(archive, &projected.ledger)?;
    let graph_coverage = projected.sources.graph_coverage(players.len());
    drop(projected.sources);
    let source_inventory = origins.uses.finish_with(|| checkpoint(cancel))?;
    checkpoint(cancel)?;
    Ok(WeaponAnimationVisitSummary {
        build: archive.build().cloned(),
        availability: projected.availability,
        row_count,
        source_inventory,
        coverage,
        graph_coverage,
        dependency_coverage,
    })
}
