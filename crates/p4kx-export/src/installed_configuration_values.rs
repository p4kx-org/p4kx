// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::num::NonZeroUsize;

use p4kx_assembly::LoadoutError;
use p4kx_extraction::{Build, CancelToken, EvidenceStatus, SourceValueState};

use super::read::Query;
use super::{
    FlightConfigurationKind, InstalledConfiguration, LoadoutOwnerSelection, LoadoutValueOwner,
    loadout_value_visit,
};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_queries::{
    CatalogRecordCoverage, DatasetAvailability, ValueSelection, ValuesOnly,
};
use crate::catalog_query_session;
use crate::catalog_v3::facility_loadout_placements::{self, FlightComponentReaders};
use crate::loadout::ledger::MountFlagCapture;

/// One physical source that failed a flight component family read.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct FlightReadFailure {
    /// Physical Record index in the original DataForge.
    pub record_index: u32,
    /// Component family requested from this Record.
    pub kind: FlightConfigurationKind,
}

/// Installed flight links from a physical ship without field or dependency assessments.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct InstalledConfigurationValues {
    /// Build of the input Archive.
    pub build: Option<Build>,
    /// Requested physical ship index.
    pub ship_record_index: u32,
    /// Presence of the original flight component families.
    pub availability: DatasetAvailability,
    /// A resolved ship with no installed configurations is still present.
    pub loadout_state: SourceValueState,
    /// Physical occurrences in Loadout order.
    pub rows: Vec<InstalledConfiguration>,
    /// Selection of this ship. Fleet selection diagnostics belong to the visit summary.
    pub loadout_selection: ValueSelection,
    /// Failure resolving the root, if any.
    pub resolution_error: Option<LoadoutError>,
    /// Sorted resolver issues for this ship.
    pub loadout_issues: Vec<&'static str>,
    /// Unreadable component owner headers, once per Record and family.
    pub unreadable_configuration_headers: Vec<FlightReadFailure>,
    /// Unreadable component bodies, including those with recoverable siblings.
    pub unreadable_configuration_bodies: Vec<FlightReadFailure>,
    /// Field origins and dependency coverage are unassessed.
    pub evidence: EvidenceStatus,
}

/// Physical selection and delivery counts for a fleet of installed flight links.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct InstalledConfigurationValueSummary {
    /// Build of the input Archive.
    pub build: Option<Build>,
    /// Presence of the original flight component families.
    pub availability: DatasetAvailability,
    /// Selected ships, including failed roots.
    pub owner_count: usize,
    /// Number of delivered occurrences.
    pub placement_count: usize,
    /// Physical selection of fleet roots.
    pub ship_selection: ValueSelection,
    /// Failed resolutions in delivery order.
    pub failed_roots: Vec<u32>,
    /// Ships reporting at least one resolver issue.
    pub owners_with_issues: usize,
    /// Field origins and dependency coverage are unassessed.
    pub evidence: EvidenceStatus,
}

impl ValuesOnly<'_, '_> {
    /// Reads installed flight links without assessing field origins or dependencies.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn read_installed_configurations(
        &self,
        ship_record_index: u32,
        cancel: Option<&CancelToken>,
    ) -> Result<InstalledConfigurationValues, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let query = Query {
                archive,
                entry,
                forge,
                cancel,
            };
            let origins = entry.record_values(archive)?;
            let projection = Projection::new(&query, &origins);
            let (ship, selection) = loadout_value_visit::read_ship(&query, ship_record_index)?;
            projection.project(ship_record_index, ship, selection)
        })
    }

    /// Visits installed flight links one ship at a time in canonical Loadout order.
    ///
    /// # Errors
    /// Returns input, Archive change, cancellation or visitor errors.
    pub fn visit_installed_configurations<E: From<CatalogError>>(
        &self,
        cancel: Option<&CancelToken>,
        mut visit: impl FnMut(&InstalledConfigurationValues) -> Result<(), E>,
    ) -> Result<InstalledConfigurationValueSummary, E> {
        self.parsed
            .project_fallible(cancel, |archive, entry, forge| {
                let query = Query {
                    archive,
                    entry,
                    forge,
                    cancel,
                };
                let origins = entry.record_values(archive)?;
                let projection = Projection::new(&query, &origins);
                let mut placement_count = 0;
                let summary = loadout_value_visit::read(
                    &query,
                    LoadoutOwnerSelection::Ships,
                    NonZeroUsize::MIN,
                    NonZeroUsize::MIN,
                    MountFlagCapture::Normalized,
                    |ship| {
                        let owner = projection.project(
                            ship.record_index,
                            Some(ship),
                            CatalogRecordCoverage::default(),
                        )?;
                        placement_count += owner.rows.len();
                        catalog_query_session::checkpoint(cancel)?;
                        visit(&owner)
                    },
                )?;
                Ok(InstalledConfigurationValueSummary {
                    build: summary.build,
                    availability: projection.availability(placement_count),
                    owner_count: summary.owner_count,
                    placement_count,
                    ship_selection: ValueSelection::physical(summary.selection),
                    failed_roots: summary.failed_roots,
                    owners_with_issues: summary.owners_with_issues,
                    evidence: EvidenceStatus::Unassessed,
                })
            })
    }
}

struct Projection<'read, 'source> {
    query: &'read Query<'source>,
    input: OriginalCatalogInput<'read, 'source>,
    flight: FlightComponentReaders<'source>,
    declared: DatasetAvailability,
}

impl<'read, 'source> Projection<'read, 'source> {
    fn new(query: &'read Query<'source>, origins: &'read CatalogOrigins) -> Self {
        Self {
            query,
            input: OriginalCatalogInput::new(query.forge, origins),
            flight: FlightComponentReaders::new(query.forge),
            declared: facility_loadout_placements::scoped_table(query.forge, Vec::new())
                .availability,
        }
    }

    const fn availability(&self, count: usize) -> DatasetAvailability {
        if count == 0 {
            self.declared
        } else {
            DatasetAvailability::Available
        }
    }

    fn project(
        &self,
        ship_record_index: u32,
        ship: Option<LoadoutValueOwner>,
        selection: CatalogRecordCoverage,
    ) -> Result<InstalledConfigurationValues, CatalogError> {
        let mut result = InstalledConfigurationValues {
            build: self.query.archive.build().cloned(),
            ship_record_index,
            availability: self.declared,
            loadout_state: if ship.is_none() && selection.unreadable_headers.is_empty() {
                SourceValueState::Absent
            } else {
                SourceValueState::Unreadable
            },
            rows: Vec::new(),
            loadout_selection: ValueSelection::physical(selection),
            resolution_error: None,
            loadout_issues: Vec::new(),
            unreadable_configuration_headers: Vec::new(),
            unreadable_configuration_bodies: Vec::new(),
            evidence: EvidenceStatus::Unassessed,
        };
        let Some(owner) = ship else {
            return Ok(result);
        };
        result.resolution_error = owner.resolution_error;
        let Some(loadout) = owner.row else {
            return Ok(result);
        };
        result.loadout_state = SourceValueState::Present;
        let mut cache = BTreeMap::new();
        result.rows = facility_loadout_placements::project_installed_configurations(
            &loadout,
            self.input.origins(),
            self.query.cancel,
            &mut |index| {
                let links = match cache.entry(index) {
                    Entry::Occupied(entry) => entry.into_mut(),
                    Entry::Vacant(entry) => entry.insert(self.flight.read_owner_values(
                        &self.input,
                        index,
                        self.query.cancel,
                        |kind, coverage| result.observe(kind, coverage),
                    )?),
                };
                Ok(links.clone())
            },
        )?;
        result.availability = self.availability(result.rows.len());
        result.loadout_issues = loadout.issues;
        Ok(result)
    }
}

impl InstalledConfigurationValues {
    fn observe(&mut self, kind: FlightConfigurationKind, coverage: CatalogRecordCoverage) {
        let failure = |record_index| FlightReadFailure { record_index, kind };
        self.unreadable_configuration_headers
            .extend(coverage.unreadable_headers.into_iter().map(failure));
        self.unreadable_configuration_bodies
            .extend(coverage.unreadable_bodies.into_iter().map(failure));
    }
}
