// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, Build, CancelToken, DataForgeEntry, SourceInventory};

use super::dependency_coverage::EquipmentDependencyCoverage;
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
    DatasetAvailability, ParsedCatalogQueries,
};

#[path = "equipment_crafter_host_query.rs"]
mod crafter_host;
#[path = "equipment_loadout_fleet.rs"]
pub(super) mod fleet;
#[path = "equipment_loadout_read.rs"]
pub(super) mod read;
pub use crafter_host::{
    CrafterHost, CrafterHostSnapshot, CrafterHostValues, read_crafter_hosts,
    read_crafter_hosts_from,
};

#[path = "equipment_loadout_cargo_visit.rs"]
mod cargo_visit;
#[path = "equipment_loadout_facility_query.rs"]
mod facility_placements;
pub use facility_placements::{
    FacilityConfigurationKind, FacilityInstance, FacilityPlacementDependency,
    LoadoutFacilityPlacementSnapshot, LoadoutFacilityPlacementVisitSummary,
    read_loadout_facility_placements, read_loadout_facility_placements_from,
    visit_loadout_facility_placements, visit_loadout_facility_placements_from,
};

#[path = "equipment_facility_interior_query.rs"]
mod facility_interiors;
pub use facility_interiors::{
    FacilityInteriorCoverageSnapshot, FacilityInteriorCoverageValues,
    FacilityInteriorPlacementSnapshot, FacilityInteriorPlacementVisitSummary,
    FacilityPlacementScope, FacilityPlacementValues, FacilityValueSummary, InteriorChild,
    InteriorChildPosition, InteriorCoverageDependency, InteriorFacilityPlacement, InteriorFinding,
    InteriorFindingKind, InteriorRoomContainer, InteriorRoomCoverage, InteriorSocPosition,
    ShipFacilityPlacementSnapshot, ShipFacilityPlacementVisitSummary, SocAttribute,
    read_facility_interior_coverage, read_facility_interior_coverage_from,
    read_facility_interior_placements, read_facility_interior_placements_from,
    read_ship_facility_placements, read_ship_facility_placements_from,
    visit_facility_interior_placements, visit_facility_interior_placements_from,
    visit_ship_facility_placements, visit_ship_facility_placements_from,
};

#[path = "installed_configuration_values.rs"]
mod installed_configuration_values;
pub use installed_configuration_values::{
    FlightReadFailure, InstalledConfigurationValueSummary, InstalledConfigurationValues,
};

#[path = "equipment_installed_configuration_query.rs"]
mod installed_configurations;
pub use installed_configurations::{
    FlightConfigurationKind, FlightConfigurationLink, InstalledConfiguration,
    InstalledConfigurationDependency, InstalledConfigurationSnapshot,
    InstalledConfigurationVisitSummary, read_installed_configurations,
    read_installed_configurations_from, visit_installed_configurations,
    visit_installed_configurations_from,
};

#[path = "loadout_value_visit.rs"]
mod loadout_value_visit;
#[path = "loadout_values.rs"]
mod loadout_values;
pub use loadout_values::{LoadoutValueOwner, LoadoutValueSummary, LoadoutValues};

#[path = "loadout_item_survey.rs"]
mod item_survey;
#[cfg(feature = "verification")]
#[path = "equipment_loadout_profile.rs"]
pub(super) mod profile;
#[path = "resolver_inputs.rs"]
mod resolver_inputs;
#[path = "equipment_loadout_roots.rs"]
mod roots;
#[path = "equipment_loadout_scope.rs"]
mod scope;
#[path = "slot_value_visit.rs"]
mod slot_value_visit;
pub use slot_value_visit::{SlotValueOwner, SlotValueSummary};
#[path = "equipment_loadout_visit.rs"]
mod visit;

pub use scope::LoadoutOwnerSelection;
pub use visit::{
    LoadoutOwnerSnapshot, LoadoutVisitSummary, visit_loadout_owners, visit_loadout_owners_from,
    visit_loadout_owners_parallel, visit_loadout_owners_parallel_from, visit_loadouts,
    visit_loadouts_from,
};

pub use crate::contract_loadout::{EntityKind as LoadoutOwnerKind, Loadout, LoadoutPort, PortType};
pub use crate::loadout::alignment::direct::{
    AlignmentDependency, AlignmentDependencyState, AlignmentRole,
};

/// Resolved canonical loadouts and their result-local source inventory.
#[derive(Debug)]
#[non_exhaustive]
pub struct LoadoutSnapshot {
    /// The Build of the original Archive.
    pub build: Option<Build>,
    /// Availability of the declared original family.
    pub availability: DatasetAvailability,
    /// Selected loadouts in Catalog order, retaining separate physical owners.
    pub rows: Vec<Loadout>,
    /// Empty source inventory for this marker-only result.
    pub source_inventory: SourceInventory,
    /// Physical output owner selection and read coverage.
    pub coverage: CatalogRecordCoverage,
    /// Actual resolver and alignment dependency coverage.
    pub dependencies: LoadoutDependencyCoverage,
}

/// The required source operations and alignment roles reached by resolution.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct LoadoutDependencyCoverage {
    /// Record and Archive Entry operations from the canonical resolver.
    pub resolver: EquipmentDependencyCoverage,
    /// Actual alignment reads in physical Record and role order.
    pub alignment: Vec<AlignmentDependency>,
}

impl LoadoutDependencyCoverage {
    /// Reports whether all required resolver and alignment dependency reads completed.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.resolver.is_complete()
            && self.alignment.iter().all(|dependency| {
                matches!(
                    dependency.state,
                    AlignmentDependencyState::Complete | AlignmentDependencyState::NotAdmitted
                )
            })
    }
}

/// Resolves loadouts for selected original Ship and Item Records.
///
/// # Errors
/// Returns Archive, source-evidence or cancellation errors.
pub fn read_loadouts(
    archive: &Archive,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
) -> Result<LoadoutSnapshot, CatalogError> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .read_loadouts(selection, cancel)
}

/// Resolves loadouts using a decoded DataForge Entry from the supplied Archive.
///
/// # Errors
/// Returns the query errors or an origin mismatch for a foreign Entry.
pub fn read_loadouts_from(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
    cancel: Option<&CancelToken>,
) -> Result<LoadoutSnapshot, CatalogError> {
    CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        cancel,
    )?
    .read_loadouts(selection, cancel)
}

impl CatalogQuerySession<'_> {
    /// Resolves selected loadouts using the session's original DataForge Entry.
    ///
    /// # Errors
    /// Returns Archive, source-evidence or cancellation errors.
    pub fn read_loadouts(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
    ) -> Result<LoadoutSnapshot, CatalogError> {
        self.parsed(cancel)?.read_loadouts(selection, cancel)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Resolves selected loadouts using the parsed original DataForge.
    ///
    /// # Errors
    /// Returns Archive, source-evidence or cancellation errors.
    pub fn read_loadouts(
        &self,
        selection: CatalogRecordSelection,
        cancel: Option<&CancelToken>,
    ) -> Result<LoadoutSnapshot, CatalogError> {
        self.project(cancel, |archive, entry, forge| {
            read::Query {
                archive,
                entry,
                forge,
                cancel,
            }
            .run(selection)
        })
    }

    #[cfg(test)]
    pub(crate) fn loadout_source_witness(
        &self,
        selection: CatalogRecordSelection,
    ) -> Result<LoadoutSnapshot, CatalogError> {
        use crate::catalog_query_session::CatalogQuerySource;

        self.project(None, |archive, source, forge| {
            read::Query {
                archive,
                entry: CatalogQuerySource::full_for_test(source.entry()),
                forge,
                cancel: None,
            }
            .run(selection)
        })
    }
}

#[cfg(test)]
#[path = "equipment_loadout_fleet_rejection_tests.rs"]
mod fleet_rejection_tests;

#[cfg(test)]
#[path = "equipment_loadout_target_tests.rs"]
mod target_tests;
