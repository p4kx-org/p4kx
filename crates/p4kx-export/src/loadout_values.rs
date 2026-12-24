// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Loadout rows with physical selection and observed failures, without optional assessments.

use std::num::NonZeroUsize;

use p4kx_assembly::LoadoutError;
use p4kx_extraction::{Build, CancelToken, EvidenceStatus, Guid};

use super::read::Query;
use super::{Loadout, LoadoutOwnerKind, LoadoutOwnerSelection, loadout_value_visit};
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogRecordCoverage, CatalogRecordSelection, DatasetAvailability, ValuesOnly,
};
use crate::loadout::ledger::MountFlagCapture;

/// One physical owner and its resolved loadout, if present.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct LoadoutValueOwner {
    /// Physical Record position, including repeated GUIDs.
    pub record_index: u32,
    /// Original Ship or Item identity.
    pub entity_guid: Guid,
    /// Category of the selected Record.
    pub entity_kind: LoadoutOwnerKind,
    /// Empty Ships have a row. Portless Items and failed resolutions have none.
    pub row: Option<Loadout>,
    /// Error resolving the root, if any.
    pub resolution_error: Option<LoadoutError>,
    /// Field origins and dependency coverage are unassessed.
    pub evidence: EvidenceStatus,
    pub(super) portless_issues: Vec<&'static str>,
}

impl LoadoutValueOwner {
    /// Borrows sorted resolver issues, including those from portless Items.
    #[must_use]
    pub fn issues(&self) -> &[&'static str] {
        self.row
            .as_ref()
            .map_or(self.portless_issues.as_slice(), Loadout::issues)
    }
}

/// Physical selection and observed outcomes for a completed loadout query.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct LoadoutValueSummary {
    /// Archive Build, when available.
    pub build: Option<Build>,
    /// Presence of the owner family in the schema.
    pub availability: DatasetAvailability,
    /// Selected owners, including failed roots.
    pub owner_count: usize,
    /// Owners that emitted a row.
    pub row_count: usize,
    /// Physical selection failures and exclusions.
    pub selection: CatalogRecordCoverage,
    /// Requested batch indices absent from this Build.
    pub missing_record_indices: Vec<u32>,
    /// Failed resolutions in delivery order.
    pub failed_roots: Vec<u32>,
    /// Owners reporting at least one issue, including portless Items.
    pub owners_with_issues: usize,
    /// Field origins and dependency coverage are unassessed even on empty selections.
    pub evidence: EvidenceStatus,
}

/// Resolved loadouts in canonical order with unassessed field origins.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct LoadoutValues {
    /// Canonical rows with physical configuration links.
    pub rows: Vec<Loadout>,
    /// Selection diagnostics and observed resolution outcomes.
    pub summary: LoadoutValueSummary,
}

impl ValuesOnly<'_, '_> {
    /// Resolves selected loadouts without assessing field origins or dependencies.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn read_loadouts(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
    ) -> Result<LoadoutValues, CatalogError> {
        let mut rows = Vec::new();
        let summary = self.loadout_values(
            LoadoutOwnerSelection::Records(selection),
            NonZeroUsize::MIN,
            NonZeroUsize::MIN,
            cancel,
            |owner| {
                rows.extend(owner.row);
                Ok::<_, CatalogError>(())
            },
        )?;
        Ok(LoadoutValues { rows, summary })
    }

    /// Visits selected loadouts in canonical order without optional assessments.
    ///
    /// # Errors
    /// Returns input, Archive change, cancellation or visitor errors.
    pub fn visit_loadouts<E: From<CatalogError>>(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&LoadoutValueOwner) -> Result<(), E>,
    ) -> Result<LoadoutValueSummary, E> {
        self.visit_loadout_owners(LoadoutOwnerSelection::Records(selection), cancel, visit)
    }

    /// Visits selected owners serially, including those without a resolved row.
    ///
    /// # Errors
    /// Returns input, Archive change, cancellation or visitor errors.
    pub fn visit_loadout_owners<E: From<CatalogError>>(
        &self,
        selection: LoadoutOwnerSelection<'_>,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&LoadoutValueOwner) -> Result<(), E>,
    ) -> Result<LoadoutValueSummary, E> {
        self.visit_loadout_owners_parallel(selection, NonZeroUsize::MIN, cancel, visit)
    }

    /// Resolves unassessed owners in bounded windows and visits them in canonical order.
    /// Callbacks run on the caller, with read-ahead bounded by the window and 32 owners.
    ///
    /// # Errors
    /// Returns input, Archive change, cancellation or visitor errors.
    pub fn visit_loadout_owners_parallel<E: From<CatalogError>>(
        &self,
        selection: LoadoutOwnerSelection<'_>,
        window: NonZeroUsize,
        cancel: Option<&CancelToken>,
        mut visit: impl FnMut(&LoadoutValueOwner) -> Result<(), E>,
    ) -> Result<LoadoutValueSummary, E> {
        self.loadout_values(selection, window, NonZeroUsize::MIN, cancel, |owner| {
            visit(&owner)
        })
    }

    /// Surveys Item declarations in parallel before visiting unassessed loadouts in order.
    /// Both stages respect the window and the survey uses at most eight workers.
    ///
    /// # Errors
    /// Returns input, Archive change, cancellation or visitor errors.
    pub fn visit_loadout_owners_with_parallel_survey<E: From<CatalogError>>(
        &self,
        selection: LoadoutOwnerSelection<'_>,
        window: NonZeroUsize,
        cancel: Option<&CancelToken>,
        mut visit: impl FnMut(&LoadoutValueOwner) -> Result<(), E>,
    ) -> Result<LoadoutValueSummary, E> {
        self.loadout_values(selection, window, window, cancel, |owner| visit(&owner))
    }

    fn loadout_values<E: From<CatalogError>>(
        &self,
        selection: LoadoutOwnerSelection<'_>,
        window: NonZeroUsize,
        survey: NonZeroUsize,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(LoadoutValueOwner) -> Result<(), E>,
    ) -> Result<LoadoutValueSummary, E> {
        self.parsed
            .project_fallible(cancel, |archive, entry, forge| {
                let query = Query {
                    archive,
                    entry,
                    forge,
                    cancel,
                };
                loadout_value_visit::read(
                    &query,
                    selection,
                    window,
                    survey,
                    MountFlagCapture::Normalized,
                    visit,
                )
            })
    }
}
