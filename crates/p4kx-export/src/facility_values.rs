// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::LoadoutError;
use p4kx_extraction::{Build, CancelToken, EvidenceStatus, SourceValueState};
use serde::Serialize;

use super::super::FacilityPlacementDependency;
use super::super::read::Query;
use super::{
    FacilityInstance, FacilityPlacementScope, InteriorCoverageDependency, InteriorRoomCoverage,
    value_read,
};
use crate::CatalogError;
use crate::catalog_queries::{DatasetAvailability, ValueSelection, ValuesOnly};

/// Room occurrences and observed failures for one physical Ship without assessed dependencies.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
#[must_use]
pub struct FacilityInteriorCoverageValues {
    /// Build of the input Archive.
    #[serde(serialize_with = "crate::catalog_queries::query_build::serialize")]
    pub build: Option<Build>,
    /// Physical Ship selector in this Build.
    pub ship_record_index: u32,
    /// Sources requested, including whether rooms were traversed.
    pub scope: FacilityPlacementScope,
    /// Admission of the selected Ship.
    pub root_state: SourceValueState,
    /// A resolved Loadout with no ports is still present.
    pub loadout_state: SourceValueState,
    /// Physical selection failures for an individual query. Fleet selection belongs to the summary.
    pub loadout_selection: ValueSelection,
    /// Failure resolving this root, serialized by kind.
    #[serde(serialize_with = "resolution_error")]
    pub resolution_error: Option<LoadoutError>,
    /// Sorted issues observed during Loadout resolution.
    pub loadout_issues: Vec<&'static str>,
    /// Failed Record and component reads for room declarations and classes.
    pub room_read_failures: Vec<InteriorCoverageDependency>,
    pub(super) rows: Vec<InteriorRoomCoverage>,
    /// Field origins and dependency coverage are unassessed.
    pub evidence: EvidenceStatus,
}

impl FacilityInteriorCoverageValues {
    /// Borrows room declarations and traversal findings, empty for Loadout-only requests.
    ///
    /// ```compile_fail
    /// use p4kx_export::catalog_queries::equipment::{
    ///     FacilityInteriorCoverageSnapshot, FacilityInteriorCoverageValues,
    /// };
    /// fn mix(
    ///     checked: &mut FacilityInteriorCoverageSnapshot,
    ///     values: FacilityInteriorCoverageValues,
    /// ) {
    ///     checked.rows = values.rows;
    /// }
    /// ```
    #[must_use]
    pub fn rows(&self) -> &[InteriorRoomCoverage] {
        &self.rows
    }
}

fn resolution_error<'a, S: serde::Serializer>(
    error: impl Into<Option<&'a LoadoutError>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    error.into().map(LoadoutError::kind).serialize(serializer)
}

/// Physical Facility occurrences for a Ship without field origins or dependency assessments.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
#[must_use]
pub struct FacilityPlacementValues {
    /// Presence of the requested source families independently of row count.
    pub availability: DatasetAvailability,
    pub(super) rows: Vec<FacilityInstance>,
    /// Selected root, Loadout outcome and original room traversal findings.
    pub coverage: FacilityInteriorCoverageValues,
    /// Failed Record and component reads for Loadout configuration links.
    pub configuration_read_failures: Vec<FacilityPlacementDependency>,
    /// Field origins and dependency coverage are unassessed.
    pub evidence: EvidenceStatus,
}

impl FacilityPlacementValues {
    /// Borrows Loadout occurrences in port order followed by requested room occurrences.
    ///
    /// ```compile_fail
    /// use p4kx_export::catalog_queries::equipment::{
    ///     FacilityPlacementValues, ShipFacilityPlacementSnapshot,
    /// };
    /// fn mix(checked: &mut ShipFacilityPlacementSnapshot, values: FacilityPlacementValues) {
    ///     checked.rows = values.rows;
    /// }
    /// ```
    #[must_use]
    pub fn rows(&self) -> &[FacilityInstance] {
        &self.rows
    }
}

/// Physical Ship selection and delivered Facility counts without a completeness assessment.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
#[must_use]
pub struct FacilityValueSummary {
    /// Build of the input Archive.
    #[serde(serialize_with = "crate::catalog_queries::query_build::serialize")]
    pub build: Option<Build>,
    /// Sources requested for every admitted Ship.
    pub scope: FacilityPlacementScope,
    /// Presence of the requested source families independently of row count.
    pub availability: DatasetAvailability,
    /// Delivered Ships, including empty owners and failed Loadouts.
    pub owner_count: usize,
    /// Number of delivered placement occurrences.
    pub placement_count: usize,
    /// Number of delivered room declarations.
    pub coverage_count: usize,
    /// Physical selection of fleet roots.
    pub ship_selection: ValueSelection,
    /// Failed Loadout resolutions in delivery order.
    pub failed_roots: Vec<u32>,
    /// Ships with at least one Loadout issue.
    pub owners_with_issues: usize,
    /// Field origins and dependency coverage are unassessed.
    pub evidence: EvidenceStatus,
}

impl ValuesOnly<'_, '_> {
    /// Reads room declarations and traversal findings without opening model helpers.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn read_facility_interior_coverage(
        &self,
        ship_record_index: u32,
        cancel: Option<&CancelToken>,
    ) -> Result<FacilityInteriorCoverageValues, CatalogError> {
        self.placement_values(ship_record_index, FacilityPlacementScope::Coverage, cancel)
            .map(|snapshot| snapshot.coverage)
    }

    /// Reads interior occurrences in direct room and attached port order.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn read_facility_interior_placements(
        &self,
        ship_record_index: u32,
        cancel: Option<&CancelToken>,
    ) -> Result<FacilityPlacementValues, CatalogError> {
        self.placement_values(ship_record_index, FacilityPlacementScope::Interior, cancel)
    }

    /// Reads Loadout occurrences without traversing rooms.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn read_loadout_facility_placements(
        &self,
        ship_record_index: u32,
        cancel: Option<&CancelToken>,
    ) -> Result<FacilityPlacementValues, CatalogError> {
        self.placement_values(ship_record_index, FacilityPlacementScope::Loadout, cancel)
    }

    /// Reads Loadout occurrences and streamed rooms for one physical Ship.
    ///
    /// # Errors
    /// Returns input, Archive change or cancellation errors.
    pub fn read_ship_facility_placements(
        &self,
        ship_record_index: u32,
        cancel: Option<&CancelToken>,
    ) -> Result<FacilityPlacementValues, CatalogError> {
        self.placement_values(ship_record_index, FacilityPlacementScope::Ship, cancel)
    }

    /// Visits interior occurrences once per admitted Ship in canonical Loadout order.
    ///
    /// # Errors
    /// Returns input, Archive change, cancellation or visitor errors.
    pub fn visit_facility_interior_placements<E: From<CatalogError>>(
        &self,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&FacilityPlacementValues) -> Result<(), E>,
    ) -> Result<FacilityValueSummary, E> {
        self.visit_facility_values(FacilityPlacementScope::Interior, cancel, visit)
    }

    /// Visits Loadout occurrences once per admitted Ship without traversing rooms.
    ///
    /// # Errors
    /// Returns input, Archive change, cancellation or visitor errors.
    pub fn visit_loadout_facility_placements<E: From<CatalogError>>(
        &self,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&FacilityPlacementValues) -> Result<(), E>,
    ) -> Result<FacilityValueSummary, E> {
        self.visit_facility_values(FacilityPlacementScope::Loadout, cancel, visit)
    }

    /// Visits Loadout and interior occurrences together once per admitted Ship.
    ///
    /// # Errors
    /// Returns input, Archive change, cancellation or visitor errors.
    pub fn visit_ship_facility_placements<E: From<CatalogError>>(
        &self,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&FacilityPlacementValues) -> Result<(), E>,
    ) -> Result<FacilityValueSummary, E> {
        self.visit_facility_values(FacilityPlacementScope::Ship, cancel, visit)
    }

    fn placement_values(
        &self,
        ship_record_index: u32,
        scope: FacilityPlacementScope,
        cancel: Option<&CancelToken>,
    ) -> Result<FacilityPlacementValues, CatalogError> {
        self.parsed.project(cancel, |archive, entry, forge| {
            let query = Query {
                archive,
                entry,
                forge,
                cancel,
            };
            value_read::selected(&query, scope, ship_record_index)
        })
    }

    fn visit_facility_values<E: From<CatalogError>>(
        &self,
        scope: FacilityPlacementScope,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&FacilityPlacementValues) -> Result<(), E>,
    ) -> Result<FacilityValueSummary, E> {
        self.parsed
            .project_fallible(cancel, |archive, entry, forge| {
                let query = Query {
                    archive,
                    entry,
                    forge,
                    cancel,
                };
                value_read::visit_all(&query, scope, visit)
            })
    }
}
