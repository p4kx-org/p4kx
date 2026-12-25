// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;
use std::time::Instant;

use p4kx_extraction::{Archive, CancelToken, EvidenceMode, Guid};

use super::jump_class::JumpEndpointRecords;
use super::name_coverage::PlacementNameCoverage;
use super::{Limits, PlacementScope, PlacementSpools, Placements};
use crate::catalog_read::original::EntryCapture;
use crate::catalog_table::DatasetAvailability;
use crate::export_ledger::ExportLedger;
use crate::harvest_locations::HarvestSurvey;
use crate::starmap_index::Index;
use crate::starmap_parse::DescriptorScope;
use crate::starmap_walk::{ObjectSelection, SystemRead};
use crate::{CatalogError, ExportAccountingError, Kind};

#[path = "starmap_container_systems.rs"]
mod systems;
use systems::read_descriptors;
pub(crate) use systems::unique_system_roots;

#[path = "starmap_shop_name_routes.rs"]
mod shop_name_routes;

#[derive(Clone, Copy)]
enum PlacementStorage<'directory> {
    Spool(&'directory Path),
    #[cfg(test)]
    Typed,
    Harvest(&'directory HarvestSurvey<'directory>),
    OpenedContainers,
    Object(ObjectSelection<'directory>),
    ShopNames(&'directory [Guid]),
    JumpEndpoints(Option<&'directory [Guid]>),
}

impl PlacementStorage<'_> {
    const fn covers_all_names(self) -> bool {
        match self {
            Self::Spool(_) | Self::ShopNames(_) => true,
            #[cfg(test)]
            Self::Typed => true,
            Self::Harvest(_)
            | Self::OpenedContainers
            | Self::Object(_)
            | Self::JumpEndpoints(_) => false,
        }
    }

    fn directory_complete(self, archive: &Archive, scope: DescriptorScope) -> bool {
        // Shop links distinguish unreadable lookups from names with no matching owner.
        (scope.placement_evidence() == EvidenceMode::Checked || matches!(self, Self::ShopNames(_)))
            && crate::export_archive_health::inventory(archive).is_none()
    }

    fn descriptor_scope(self, jump_endpoints: bool, evidence: EvidenceMode) -> DescriptorScope {
        match self {
            Self::Harvest(survey) => DescriptorScope::Harvest {
                read_presets: survey.reads_presets(),
                evidence,
            },
            Self::Object(ObjectSelection::Loot(_)) => DescriptorScope::LootPlacements,
            Self::Object(ObjectSelection::Records(_)) if evidence == EvidenceMode::ValuesOnly => {
                DescriptorScope::ObjectValues
            }
            Self::OpenedContainers | Self::Object(ObjectSelection::Records(_)) => {
                DescriptorScope::OpenedContainers
            }
            Self::ShopNames(_) => DescriptorScope::ShopNames(evidence),
            Self::Spool(_) => DescriptorScope::Catalog { jump_endpoints },
            Self::JumpEndpoints(None) => DescriptorScope::JumpInventory(evidence),
            Self::JumpEndpoints(Some(_)) => DescriptorScope::Catalog {
                jump_endpoints: true,
            },
            #[cfg(test)]
            Self::Typed => DescriptorScope::Catalog { jump_endpoints },
        }
    }
}

impl Placements {
    #[cfg(test)]
    pub(crate) fn read(
        archive: &Archive,
        cancel: Option<&CancelToken>,
        capture: &EntryCapture<'_>,
        scope: PlacementScope,
    ) -> Result<Self, CatalogError> {
        Self::read_within(archive, cancel, Limits::default(), capture, scope)
    }

    pub(crate) fn read_for_catalog(
        archive: &Archive,
        cancel: Option<&CancelToken>,
        limits: Limits,
        capture: &EntryCapture<'_>,
        scope: PlacementScope,
        endpoints: &JumpEndpointRecords,
        directory: &Path,
    ) -> Result<Self, CatalogError> {
        Self::read_scoped(
            (archive, None),
            cancel,
            limits,
            capture,
            scope,
            Some(endpoints),
            PlacementStorage::Spool(directory),
        )
    }

    #[cfg(test)]
    pub(crate) fn read_within(
        archive: &Archive,
        cancel: Option<&CancelToken>,
        limits: Limits,
        capture: &EntryCapture<'_>,
        scope: PlacementScope,
    ) -> Result<Self, CatalogError> {
        Self::read_scoped(
            (archive, None),
            cancel,
            limits,
            capture,
            scope,
            None,
            PlacementStorage::Typed,
        )
    }

    pub(crate) fn read_for_harvest(
        archive: &Archive,
        cancel: Option<&CancelToken>,
        limits: Limits,
        capture: &EntryCapture<'_>,
        harvest: &HarvestSurvey<'_>,
    ) -> Result<Self, CatalogError> {
        Self::read_scoped(
            (archive, None),
            cancel,
            limits,
            capture,
            PlacementScope::RecordSelection,
            None,
            PlacementStorage::Harvest(harvest),
        )
    }

    pub(crate) fn read_loot_seeds(
        archive: &Archive,
        index: &Index<'_>,
        cancel: Option<&CancelToken>,
        limits: Limits,
        capture: &EntryCapture<'_>,
        scope: PlacementScope,
    ) -> Result<Self, CatalogError> {
        match scope {
            PlacementScope::RecordSelection => {
                Self::read_for_objects(archive, index, cancel, limits, capture, &[])
            }
            PlacementScope::ArchiveInventory => Self::read_scoped(
                (archive, Some(index)),
                cancel,
                limits,
                capture,
                scope,
                None,
                PlacementStorage::OpenedContainers,
            ),
        }
    }

    /// Retains the sorted requested Record placements and all physical Loot seeds.
    pub(crate) fn read_for_objects(
        archive: &Archive,
        index: &Index<'_>,
        cancel: Option<&CancelToken>,
        limits: Limits,
        capture: &EntryCapture<'_>,
        guids: &[Guid],
    ) -> Result<Self, CatalogError> {
        if !guids.is_sorted() {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        Self::read_scoped(
            (archive, Some(index)),
            cancel,
            limits,
            capture,
            PlacementScope::RecordSelection,
            None,
            PlacementStorage::Object(ObjectSelection::Loot(guids)),
        )
    }

    pub(crate) fn read_for_placement_records(
        archive: &Archive,
        cancel: Option<&CancelToken>,
        limits: Limits,
        capture: &EntryCapture<'_>,
        guids: &[Guid],
    ) -> Result<Self, CatalogError> {
        if !guids.is_sorted() {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        Self::read_scoped(
            (archive, None),
            cancel,
            limits,
            capture,
            PlacementScope::ArchiveInventory,
            None,
            PlacementStorage::Object(ObjectSelection::Records(guids)),
        )
    }

    pub(crate) fn read_for_jump_endpoints(
        archive: &Archive,
        cancel: Option<&CancelToken>,
        limits: Limits,
        capture: &EntryCapture<'_>,
        scope: PlacementScope,
        endpoints: &JumpEndpointRecords,
        records: Option<&[Guid]>,
    ) -> Result<Self, CatalogError> {
        if records.is_some_and(|guids| !guids.is_sorted()) {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        Self::read_scoped(
            (archive, None),
            cancel,
            limits,
            capture,
            scope,
            Some(endpoints),
            PlacementStorage::JumpEndpoints(records),
        )
    }

    fn empty_inventory(
        archive: &Archive,
        capture: &EntryCapture<'_>,
        endpoints: Option<&JumpEndpointRecords>,
        directory_complete: bool,
        storage: PlacementStorage<'_>,
    ) -> Result<Self, CatalogError> {
        if endpoints.is_some() && capture.source_uses().evidence_mode() == EvidenceMode::Checked {
            capture
                .source_uses()
                .observe_root_directory_paths(archive)?;
        }
        let availability = DatasetAvailability::from_observation(directory_complete, false);
        Ok(Self {
            instance_availability: Some(availability),
            spools: PlacementSpools {
                location_physics_availability: Some(availability),
                ..PlacementSpools::default()
            },
            endpoint_inventory_complete: directory_complete
                && endpoints.is_some_and(|records| records.complete),
            name_coverage: PlacementNameCoverage {
                directory_complete,
                descriptors_complete: storage.covers_all_names(),
                routes_complete: storage.covers_all_names(),
            },
            ..Self::default()
        })
    }

    fn read_scoped(
        (archive, index): (&Archive, Option<&Index<'_>>),
        cancel: Option<&CancelToken>,
        limits: Limits,
        capture: &EntryCapture<'_>,
        scope: PlacementScope,
        endpoints: Option<&JumpEndpointRecords>,
        storage: PlacementStorage<'_>,
    ) -> Result<Self, CatalogError> {
        check_cancelled(cancel)?;
        let started = Instant::now();
        let owned = index.is_none().then(|| Index::new(archive));
        let index = index
            .or(owned.as_ref())
            .filter(|index| std::ptr::eq(index.entries, archive.entries()))
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let systems = index.systems();
        let descriptor_scope =
            storage.descriptor_scope(endpoints.is_some(), capture.source_uses().evidence_mode());
        let directory_complete = storage.directory_complete(archive, descriptor_scope);
        if systems.is_empty() && matches!(scope, PlacementScope::ArchiveInventory) {
            return Self::empty_inventory(archive, capture, endpoints, directory_complete, storage);
        }
        let bounds = (limits.source_children, descriptor_scope);
        let roots = read_descriptors(archive, index, systems, cancel, bounds, capture)?;
        let mut ledger = roots.read.ledger;
        let system_count = roots.system_count;
        check_cancelled(cancel)?;
        let (read, mut spools) = systems::walk_systems(
            index,
            &roots.read.bodies,
            &roots.systems,
            cancel,
            limits,
            (archive, capture, endpoints),
            storage,
        )?;
        drop(roots.read.bodies);
        check_cancelled(cancel)?;
        let routes_complete = finish_route_coverage(&read, &mut ledger);
        let complete = directory_complete && routes_complete && roots.all_roots;
        spools.finish_grid_scope(storage, complete, &ledger);
        let availability =
            DatasetAvailability::from_observation(directory_complete, system_count != 0);
        let mut placements = Self {
            instance_availability: Some(availability),
            ledger,
            spools,
            name_coverage: PlacementNameCoverage {
                directory_complete,
                descriptors_complete: roots.names_complete,
                routes_complete: storage.covers_all_names() && routes_complete,
            },
            ..Self::default()
        };
        placements.finish(index, system_count, read, scope, (archive, capture))?;
        placements.finish_scope_coverage(capture, endpoints, routes_complete, roots.read.survey);
        placements.report.elapsed = started.elapsed();
        Ok(placements)
    }

    fn has_complete_endpoints(
        &self,
        routes_complete: bool,
        endpoints: Option<&JumpEndpointRecords>,
    ) -> bool {
        routes_complete
            && !self
                .ledger
                .incomplete_inventories
                .contains(&Kind::StarmapObjects)
            && endpoints.is_some_and(|records| records.complete)
            && self.counts.unreadable == 0
            && self.counts.missing == 0
    }
}

impl PlacementSpools {
    fn finish_grid_scope(
        &mut self,
        storage: PlacementStorage<'_>,
        complete: bool,
        ledger: &ExportLedger,
    ) {
        if !matches!(storage, PlacementStorage::Spool(_)) {
            return;
        }
        let readable = complete
            && !ledger
                .incomplete_inventories
                .contains(&Kind::StarmapObjects);
        if matches!(
            self.location_physics_availability,
            Some(DatasetAvailability::Available)
        ) {
            return;
        }
        if !readable {
            self.location_physics_availability = Some(DatasetAvailability::Unavailable);
        } else if self.location_physics_availability.is_none() {
            self.location_physics_availability = Some(DatasetAvailability::Absent);
        }
    }
}

pub(crate) fn finish_route_coverage(read: &[SystemRead], ledger: &mut ExportLedger) -> bool {
    if read.iter().any(|system| system.placement_budget_exhausted) {
        ledger.incomplete_inventory(Kind::StarmapObjects);
    }
    read.iter().all(|system| !system.routes_incomplete)
}

fn check_cancelled(cancel: Option<&CancelToken>) -> Result<(), CatalogError> {
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(CatalogError::Cancelled);
    }
    Ok(())
}
