// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, Build, CancelToken, EvidenceStatus, SourceValueState, SourcedValue,
};

use super::EquipmentEntryFailure;
use super::weapon_animation::{self, CandidateVisit, WeaponPlayerAnimationCandidate};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_projections::weapon_reload::WeaponAnimationProjection;
use crate::catalog_queries::{
    CatalogRecordSelection, DatasetAvailability, ValueSelection, ValuesOnly,
};
use crate::catalog_query_session;

/// Candidates for one physical Item without field or dependency assessment.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct WeaponAnimationValues {
    /// Build identified by the Archive when available.
    pub build: Option<Build>,
    /// Availability of a readable database in the reached graph.
    pub availability: DatasetAvailability,
    /// Matching options in canonical order, including repeated matches.
    pub rows: Vec<WeaponPlayerAnimationCandidate>,
    /// Physical selection failures for the requested Item.
    pub selection: ValueSelection,
    /// Player read state, or no state when the Item requires no graph.
    pub player_state: Option<SourceValueState>,
    /// Failed reads or projections of reached physical Entries.
    pub failed_entries: Vec<EquipmentEntryFailure>,
    /// Source and dependency assessment status for this query.
    pub evidence: EvidenceStatus,
}

/// Terminal counts and read failures for a values-only candidate visit.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct WeaponAnimationValueSummary {
    /// Build identified by the Archive when available.
    pub build: Option<Build>,
    /// Availability of a readable database in the reached graph.
    pub availability: DatasetAvailability,
    /// Number of emitted candidates.
    pub row_count: usize,
    /// Physical selection failures for the requested Items.
    pub selection: ValueSelection,
    /// Player read state, or no state when no selected Item requires the graph.
    pub player_state: Option<SourceValueState>,
    /// Failed reads or projections of reached physical Entries.
    pub failed_entries: Vec<EquipmentEntryFailure>,
    /// Source and dependency assessment status for this visit.
    pub evidence: EvidenceStatus,
}

impl ValuesOnly<'_, '_> {
    /// Supplies animation candidates for one physical Item without assessing dependencies.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_weapon_animation_candidates<T>(
        &self,
        record_index: u32,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(WeaponAnimationValues) -> T,
    ) -> Result<T, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let origins = entry.record_values(archive)?;
            let input = OriginalCatalogInput::new(forge, &origins);
            let (rows, visit) =
                weapon_animation::collect_selected(archive, &input, record_index, cancel)?;
            let summary = visit.values(archive);
            catalog_query_session::checkpoint(cancel)?;
            Ok(inspect(WeaponAnimationValues {
                build: summary.build,
                availability: summary.availability,
                rows,
                selection: summary.selection,
                player_state: summary.player_state,
                failed_entries: summary.failed_entries,
                evidence: summary.evidence,
            }))
        })
    }

    /// Streams animation candidates in canonical order without assessing dependencies.
    /// Stage callback results until the visit succeeds.
    ///
    /// # Errors
    /// Returns input, Archive-change, cancellation or visitor errors.
    pub fn visit_weapon_animation_candidates<E: From<CatalogError>>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        mut visit: impl FnMut(&WeaponPlayerAnimationCandidate) -> Result<(), E>,
    ) -> Result<WeaponAnimationValueSummary, E> {
        self.parsed
            .project_fallible(cancel, |archive, entry, forge| {
                let origins = entry.record_values(archive)?;
                let input = OriginalCatalogInput::new(forge, &origins);
                let result =
                    weapon_animation::visit_selected(archive, &input, selection, cancel, |row| {
                        visit(&row)
                    })?;
                Ok(result.values(archive))
            })
    }
}

impl CandidateVisit<'_> {
    fn values(self, archive: &Archive) -> WeaponAnimationValueSummary {
        WeaponAnimationValueSummary {
            build: archive.build().cloned(),
            availability: self.projected.availability,
            row_count: self.row_count,
            selection: ValueSelection::physical(self.coverage),
            player_state: self
                .projected
                .sources
                .player
                .as_ref()
                .map(SourcedValue::state),
            failed_entries: self.projected.failed_entries(),
            evidence: EvidenceStatus::Unassessed,
        }
    }
}

impl WeaponAnimationProjection<'_> {
    pub(super) fn failed_entries(&self) -> Vec<EquipmentEntryFailure> {
        self.ledger
            .entries
            .iter()
            .filter_map(EquipmentEntryFailure::from_observation)
            .collect()
    }
}

#[cfg(test)]
#[path = "equipment_weapon_animation_values_tests.rs"]
mod tests;
