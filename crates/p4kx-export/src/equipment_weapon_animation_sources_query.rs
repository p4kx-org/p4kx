// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective access to the original Player Mannequin graph.

use p4kx_assembly::Entities;
use p4kx_extraction::{
    Archive, Build, CancelToken, DataForgeEntry, EvidenceStatus, SourceInventory,
};

use super::{EquipmentDependencyCoverage, EquipmentEntryFailure};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projections::weapon_reload::{self, WeaponAnimationProjection};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, DatasetAvailability, ParsedCatalogQueries,
    ValuesOnly,
};
use crate::catalog_query_session;

pub use crate::catalog_projections::weapon_reload::{
    MannequinActorBinding, MannequinAssetLink, MannequinAssetState, MannequinBranch,
    MannequinBranchVisit, MannequinController, MannequinDatabase, MannequinDatabaseScopes,
    MannequinDeclaration, MannequinFragmentOption, MannequinFragmentSelector,
    MannequinFragmentStatus, MannequinNode, MannequinScope, MannequinScopeImport,
    MannequinSelectorNode, MannequinSubDatabase, MannequinTagDefinition, PlayerMotion,
    PlayerMotionComponent, WeaponAnimationGraphCoverage, WeaponAnimationSources,
};
pub use crate::catalog_read::loose_archive_path::{LooseArchivePath, LooseArchivePathState};
pub use crate::catalog_read::original::{
    PhysicalEntryIdentity, PhysicalEntryRef, SourceXmlAttribute,
};

/// The original graph reached from the physical Player Records of one Archive.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct WeaponAnimationSourcesSnapshot<'source> {
    /// Exact Build identified by the Archive when available.
    pub build: Option<&'source Build>,
    /// Availability of a readable database in the reached graph.
    pub availability: DatasetAvailability,
    /// Canonical authored graph within the Player scope.
    pub sources: WeaponAnimationSources<'source>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Observations about the Player Records and graph scopes.
    pub graph_coverage: WeaponAnimationGraphCoverage,
    /// Failed required operations on reached Archive Entries.
    pub dependency_coverage: EquipmentDependencyCoverage,
}

/// Physical Player graph with unassessed origins and dependency scope.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct WeaponAnimationSourceValues<'source> {
    /// Build identified by the Archive when available.
    pub build: Option<&'source Build>,
    /// Availability of a readable database in the reached graph.
    pub availability: DatasetAvailability,
    /// Player records, bindings and XML documents in canonical order.
    pub sources: WeaponAnimationSources<'source>,
    /// Failed reads or projections of reached physical Entries.
    pub failed_entries: Vec<EquipmentEntryFailure>,
    /// Source and dependency assessment status for this query.
    pub evidence: EvidenceStatus,
}

/// Supplies the source graph reached from Player animation component locators.
///
/// The query opens original Player Records and their reached Mannequin documents.
/// It reads no Item bodies, localization or animation clip payloads.
///
/// # Errors
/// Returns input, source-accounting, Archive-change or cancellation errors.
pub fn with_player_weapon_animation_sources<T>(
    archive: &Archive,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(WeaponAnimationSourcesSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .with_player_weapon_animation_sources(cancel, inspect)
}

/// Supplies the same graph using the original decoded DataForge Entry.
///
/// # Errors
/// Returns query errors or a source-origin mismatch for a foreign Entry.
pub fn with_player_weapon_animation_sources_from<T>(
    archive: &Archive,
    entry: &DataForgeEntry,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(WeaponAnimationSourcesSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .with_player_weapon_animation_sources(cancel, inspect)
}

impl CatalogQuerySession<'_> {
    /// Supplies the Player graph through this Archive session.
    ///
    /// # Errors
    /// Returns input, source-accounting, Archive-change or cancellation errors.
    pub fn with_player_weapon_animation_sources<T>(
        &self,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(WeaponAnimationSourcesSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed(cancel)?
            .with_player_weapon_animation_sources(cancel, inspect)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Supplies the Player graph through this parsed DataForge view.
    ///
    /// # Errors
    /// Returns source-accounting, Archive-change or cancellation errors.
    pub fn with_player_weapon_animation_sources<T>(
        &self,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(WeaponAnimationSourcesSnapshot<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            let origins = entry.records(archive)?;
            let input = OriginalCatalogInput::new(forge, &origins);
            let (projected, player_count) = project(archive, &input, cancel)?;
            let graph_coverage = projected.sources.graph_coverage(player_count);
            let mut dependency_coverage = EquipmentDependencyCoverage::default();
            dependency_coverage.finish(archive, &projected.ledger)?;
            let source_inventory = origins
                .uses
                .finish_with(|| catalog_query_session::checkpoint(cancel))?;
            catalog_query_session::checkpoint(cancel)?;
            Ok(inspect(WeaponAnimationSourcesSnapshot {
                build: archive.build(),
                availability: projected.availability,
                sources: projected.sources,
                source_inventory,
                graph_coverage,
                dependency_coverage,
            }))
        })
    }
}

impl ValuesOnly<'_, '_> {
    /// Supplies the reached Player graph without assessing origins or dependency coverage.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_player_weapon_animation_sources<T>(
        &self,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(WeaponAnimationSourceValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let origins = entry.record_values(archive)?;
            let input = OriginalCatalogInput::new(forge, &origins);
            let (projected, _) = project(archive, &input, cancel)?;
            let failed_entries = projected.failed_entries();
            catalog_query_session::checkpoint(cancel)?;
            Ok(inspect(WeaponAnimationSourceValues {
                build: archive.build(),
                availability: projected.availability,
                sources: projected.sources,
                failed_entries,
                evidence: EvidenceStatus::Unassessed,
            }))
        })
    }
}

fn project<'source>(
    archive: &Archive,
    input: &OriginalCatalogInput<'source, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<(WeaponAnimationProjection<'source>, usize), CatalogError> {
    let players = Entities::records_of_class(input.forge(), "Player");
    catalog_query_session::checkpoint(cancel)?;
    let projected = weapon_reload::project_sources(archive, &players, input, cancel)?;
    Ok((projected, players.len()))
}
