// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::super::{FacilityPlacementDependency, read::Query};
use super::{
    FacilityInstance, FacilityInteriorCoverageSnapshot, FacilityInteriorPlacementSnapshot,
    FacilityInteriorPlacementVisitSummary,
    read_scope::{self, Scope},
    visit,
};
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, DatasetAvailability, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, CancelToken, DataForgeEntry, SourceValueState};

/// Ship placements in Loadout order followed by streamed room occurrences.
#[derive(Debug)]
#[must_use]
#[non_exhaustive]
pub struct ShipFacilityPlacementSnapshot {
    /// Availability of placement source declarations in the Archive.
    pub availability: DatasetAvailability,
    /// Each row retains the physical ship, placement source and ordered configuration links.
    pub rows: Vec<FacilityInstance>,
    /// Ship, Loadout and room traversal coverage. Use `is_complete` to include the port branch.
    pub coverage: FacilityInteriorCoverageSnapshot,
    /// Physical configuration reads for the Loadout branch.
    pub configuration_dependencies: Vec<FacilityPlacementDependency>,
}

impl serde::Serialize for ShipFacilityPlacementSnapshot {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct as _;

        let mut result = serializer.serialize_struct("ShipFacilityPlacementSnapshot", 6)?;
        result.serialize_field("version", &1_u32)?;
        result.serialize_field("availability", &self.availability)?;
        result.serialize_field("complete", &self.is_complete())?;
        result.serialize_field("rows", &self.rows)?;
        result.serialize_field("coverage", &self.coverage)?;
        result.serialize_field(
            "configurationDependencies",
            &self.configuration_dependencies,
        )?;
        result.end()
    }
}

impl ShipFacilityPlacementSnapshot {
    /// Reports whether the requested ship was admitted and both paths were read conclusively.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.coverage.root_state == SourceValueState::Present
            && self.coverage.complete
            && self
                .configuration_dependencies
                .iter()
                .copied()
                .all(FacilityPlacementDependency::is_complete)
    }

    pub(super) fn into_interior(self) -> FacilityInteriorPlacementSnapshot {
        FacilityInteriorPlacementSnapshot {
            availability: self.availability,
            rows: self.rows,
            coverage: self.coverage,
        }
    }
}

/// Visit totals across both Loadout and streamed room placements.
pub type ShipFacilityPlacementVisitSummary = FacilityInteriorPlacementVisitSummary;

/// Reads both placement sources for one physical ship.
///
/// # Errors
/// Returns source, archive-change or cancellation errors.
pub fn read_ship_facility_placements(
    archive: &Archive,
    ship_record_index: u32,
    cancel: Option<&CancelToken>,
) -> Result<ShipFacilityPlacementSnapshot, CatalogError> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .read_ship_facility_placements(ship_record_index, cancel)
}

/// Reads both placement sources for one physical ship.
///
/// # Errors
/// Returns source, archive-change or cancellation errors.
pub fn read_ship_facility_placements_from(
    archive: &Archive,
    entry: &DataForgeEntry,
    ship_record_index: u32,
    cancel: Option<&CancelToken>,
) -> Result<ShipFacilityPlacementSnapshot, CatalogError> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .read_ship_facility_placements(ship_record_index, cancel)
}

impl CatalogQuerySession<'_> {
    /// Reads both placement sources for one physical ship.
    ///
    /// # Errors
    /// Returns source, archive-change or cancellation errors.
    pub fn read_ship_facility_placements(
        &self,
        ship_record_index: u32,
        cancel: Option<&CancelToken>,
    ) -> Result<ShipFacilityPlacementSnapshot, CatalogError> {
        self.parsed(cancel)?
            .read_ship_facility_placements(ship_record_index, cancel)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Reads both placement sources for one physical ship.
    ///
    /// # Errors
    /// Returns source, archive-change or cancellation errors.
    pub fn read_ship_facility_placements(
        &self,
        ship_record_index: u32,
        cancel: Option<&CancelToken>,
    ) -> Result<ShipFacilityPlacementSnapshot, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            read_scope::selected(
                &Query {
                    archive,
                    entry,
                    forge,
                    cancel,
                },
                ship_record_index,
                Scope::Ship,
            )
        })
    }
}

/// Visits both placement sources once per admitted ship.
///
/// # Errors
/// Returns source, archive-change, callback or cancellation errors.
pub fn visit_ship_facility_placements<E: From<CatalogError>>(
    archive: &Archive,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(&ShipFacilityPlacementSnapshot) -> Result<(), E>,
) -> Result<ShipFacilityPlacementVisitSummary, E> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .visit_ship_facility_placements(cancel, visit)
}

/// Visits both placement sources once per admitted ship.
///
/// # Errors
/// Returns source, archive-change, callback or cancellation errors.
pub fn visit_ship_facility_placements_from<E: From<CatalogError>>(
    archive: &Archive,
    entry: &DataForgeEntry,
    cancel: Option<&CancelToken>,
    visit: impl FnMut(&ShipFacilityPlacementSnapshot) -> Result<(), E>,
) -> Result<ShipFacilityPlacementVisitSummary, E> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .visit_ship_facility_placements(cancel, visit)
}

impl CatalogQuerySession<'_> {
    /// Visits both placement sources once per admitted ship.
    ///
    /// # Errors
    /// Returns source, archive-change, callback or cancellation errors.
    pub fn visit_ship_facility_placements<E: From<CatalogError>>(
        &self,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&ShipFacilityPlacementSnapshot) -> Result<(), E>,
    ) -> Result<ShipFacilityPlacementVisitSummary, E> {
        self.parsed(cancel)?
            .visit_ship_facility_placements(cancel, visit)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Visits both placement sources once per admitted ship.
    ///
    /// # Errors
    /// Returns source, archive-change, callback or cancellation errors.
    pub fn visit_ship_facility_placements<E: From<CatalogError>>(
        &self,
        cancel: Option<&CancelToken>,
        visit: impl FnMut(&ShipFacilityPlacementSnapshot) -> Result<(), E>,
    ) -> Result<ShipFacilityPlacementVisitSummary, E> {
        let mut visit = visit;
        self.project_fallible(cancel, |archive, entry, forge| {
            visit::visit_all(
                &Query {
                    archive,
                    entry,
                    forge,
                    cancel,
                },
                Scope::Ship,
                |snapshot| visit(&snapshot),
            )
        })
    }
}
