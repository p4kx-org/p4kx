// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, DataForge, Guid};
use std::collections::hash_map::Entry as MapEntry;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::catalog_read::original::EntryCapture;
use crate::catalog_rows::spool::RowSpool;
use crate::catalog_table::{CatalogTable, DatasetAvailability};
use crate::entry_source;
use crate::export_ledger::ExportLedger;
use crate::starmap_index::{Index, unreferenced};
use crate::starmap_parse::PlacementSurvey;
use crate::starmap_report::{ContainerCounts, Placement, StarmapReport, apart, clip};
use crate::starmap_walk::{Opened, SystemRead};
use crate::{CatalogError, ExportAccountingError, Filter, HealthText, Kind};

use jump_endpoint::JumpEndpoint;
use jump_operating::OperatingResolver;

#[cfg(test)]
use self::instance::ContainerInstance;
#[cfg(test)]
use self::location_instance::LocationInstance;
use self::proof::{PlacementEvidence, PlacementProof};
use crate::starmap_walk::HarvestOccurrence;

#[path = "starmap_container_read.rs"]
mod read;
pub(crate) use read::{finish_route_coverage, unique_system_roots};

#[path = "starmap_name_coverage.rs"]
pub(crate) mod name_coverage;

#[path = "starmap_jump_class.rs"]
pub(crate) mod jump_class;
#[path = "starmap_jump_endpoint.rs"]
pub(crate) mod jump_endpoint;
#[path = "starmap_jump_gate.rs"]
pub(crate) mod jump_gate;
#[path = "starmap_jump_operating.rs"]
pub(crate) mod jump_operating;

#[path = "starmap_container_instance.rs"]
pub(crate) mod instance;

#[path = "starmap_terrain.rs"]
pub(crate) mod terrain;

#[path = "starmap_placement_proof.rs"]
pub(crate) mod proof;

#[path = "starmap_location_declaration.rs"]
pub(crate) mod location_declaration;
#[path = "starmap_location_instance.rs"]
pub(crate) mod location_instance;

#[path = "starmap_unresolved_container_link.rs"]
pub(crate) mod unresolved;

#[cfg(test)]
#[path = "starmap_installed_witness.rs"]
mod installed_witness;

#[cfg(test)]
#[path = "starmap_installed_jump_endpoints.rs"]
mod installed_jump_endpoints;

#[cfg(test)]
#[path = "starmap_collect_tests.rs"]
mod collect_tests;

#[cfg(test)]
#[path = "starmap_harvest_placement_tests.rs"]
mod harvest_placement_tests;

#[cfg(test)]
#[path = "starmap_loot_placement_tests.rs"]
mod loot_placement_tests;

pub(crate) use crate::StarmapTraversalBudget as Limits;

/// The catalog scope that requires reading system containers.
#[derive(Clone, Copy)]
pub(crate) enum PlacementScope {
    RecordSelection,
    ArchiveInventory,
}

impl PlacementScope {
    pub(crate) fn for_catalog(forge: &DataForge<'_>, filter: Option<&Filter>) -> Option<Self> {
        let wanted = forge.records().any(|record| {
            record
                .record_path()
                .is_ok_and(|path| Self::admits_loot_path(path, filter))
        });
        if wanted {
            Some(Self::RecordSelection)
        } else {
            filter.is_none().then_some(Self::ArchiveInventory)
        }
    }

    pub(crate) fn admits_loot_path(path: &str, filter: Option<&Filter>) -> bool {
        [
            Kind::StarmapObjects.records(),
            Kind::HarvestableProviderPresets.records(),
        ]
        .iter()
        .any(|rule| rule.matches_path(path))
            && filter.is_none_or(|filter| filter.matches(path))
    }
}

#[derive(Debug, Default)]
pub(crate) struct PlacementSpools {
    pub(crate) containers: Option<RowSpool>,
    pub(crate) locations: Option<RowSpool>,
    pub(crate) unresolved: Option<RowSpool>,
    pub(crate) location_physics_grids: Option<RowSpool>,
    pub(crate) location_physics_availability: Option<DatasetAvailability>,
}

/// The placements of the Starmap Records in the system containers of an Archive.
#[derive(Debug, Default)]
pub(crate) struct Placements {
    pub(crate) ledger: ExportLedger,
    by_record: HashMap<Guid, Placement>,
    ambiguous: HashMap<Guid, Option<Arc<[PlacementProof; 2]>>>,
    pub(crate) counts: ContainerCounts,
    pub(crate) placement_routes_incomplete: bool,
    pub(crate) name_coverage: name_coverage::PlacementNameCoverage,
    pub(crate) loot_survey: Option<PlacementSurvey>,
    pub(crate) report: StarmapReport,
    spools: PlacementSpools,
    #[cfg(test)]
    instances: Vec<ContainerInstance>,
    #[cfg(test)]
    locations: Vec<LocationInstance>,
    #[cfg(test)]
    unresolved: Vec<unresolved::UnresolvedContainerLink>,
    pub(crate) harvest_occurrences: Vec<HarvestOccurrence>,
    jump_endpoints: Vec<JumpEndpoint>,
    pub(crate) verified_missing_jump_targets: Vec<HealthText>,
    endpoint_inventory_complete: bool,
    instance_availability: Option<DatasetAvailability>,
    /// Every container below the system folder: those the walk opened, each with the record it
    /// hangs below, then those it did not reach, with none.
    pub(crate) opened: Vec<Opened>,
}

impl Placements {
    pub(crate) fn release_record_lookup(&mut self) {
        self.by_record = HashMap::new();
        self.ambiguous = HashMap::new();
    }

    pub(crate) fn take_spools(&mut self) -> (DatasetAvailability, PlacementSpools) {
        (
            self.instance_availability
                .unwrap_or(DatasetAvailability::Unavailable),
            std::mem::take(&mut self.spools),
        )
    }

    #[cfg(test)]
    pub(crate) fn take_instances(&mut self) -> CatalogTable<ContainerInstance> {
        CatalogTable {
            availability: self
                .instance_availability
                .unwrap_or(DatasetAvailability::Unavailable),
            rows: std::mem::take(&mut self.instances),
        }
    }

    #[cfg(test)]
    pub(crate) fn take_locations(&mut self) -> CatalogTable<LocationInstance> {
        CatalogTable {
            availability: self
                .instance_availability
                .unwrap_or(DatasetAvailability::Unavailable),
            rows: std::mem::take(&mut self.locations),
        }
    }

    #[cfg(test)]
    pub(crate) fn take_unresolved(&mut self) -> CatalogTable<unresolved::UnresolvedContainerLink> {
        CatalogTable {
            availability: self
                .instance_availability
                .unwrap_or(DatasetAvailability::Unavailable),
            rows: std::mem::take(&mut self.unresolved),
        }
    }

    pub(crate) fn join_jump_operators(
        &mut self,
        entities: &p4kx_assembly::Entities<'_>,
        input: &crate::build::original_input::OriginalCatalogInput<'_, '_>,
        cancel: Option<&CancelToken>,
    ) -> Result<HashSet<u32>, CatalogError> {
        let mut resolver = OperatingResolver::new(entities, input, cancel);
        self.jump_endpoints = std::mem::take(&mut self.jump_endpoints)
            .into_iter()
            .map(|row| row.with_operating(&mut resolver))
            .collect::<Result<_, _>>()?;
        Ok(resolver.into_selected())
    }

    pub(crate) fn jump_connection_availability(&self) -> DatasetAvailability {
        if self.endpoint_inventory_complete
            && self
                .jump_endpoints
                .iter()
                .all(JumpEndpoint::partner_scope_complete)
        {
            DatasetAvailability::Absent
        } else {
            DatasetAvailability::Unavailable
        }
    }

    pub(crate) fn take_jump_endpoints(&mut self) -> CatalogTable<JumpEndpoint> {
        CatalogTable {
            availability: if self.endpoint_inventory_complete {
                self.instance_availability
                    .unwrap_or(DatasetAvailability::Unavailable)
            } else {
                DatasetAvailability::Unavailable
            },
            rows: std::mem::take(&mut self.jump_endpoints),
        }
    }

    pub(crate) fn get(&self, record: Guid) -> Option<&Placement> {
        self.by_record.get(&record)
    }

    pub(crate) fn is_ambiguous(&self, record: Guid) -> bool {
        self.ambiguous.contains_key(&record)
    }

    pub(crate) fn ambiguity_proof(&self, record: Guid) -> Option<PlacementEvidence> {
        self.ambiguous
            .get(&record)
            .and_then(Option::as_ref)
            .map(|proof| PlacementEvidence::Ambiguous(Arc::clone(proof)))
    }

    fn finish(
        &mut self,
        index: &Index<'_>,
        roots: usize,
        read: Vec<SystemRead>,
        scope: PlacementScope,
        (archive, capture): (&Archive, &EntryCapture<'_>),
    ) -> Result<(), CatalogError> {
        self.counts.systems = roots;
        let mut opened = HashSet::new();
        let named = self.merge_systems(read, &mut opened, scope);
        self.counts.ambiguous = self.ambiguous.len();
        self.report
            .containers
            .push(format!("{named} containers name starmap records"));
        for record in self.ambiguous.keys() {
            self.by_record.remove(record);
        }
        self.report.unreferenced = unreferenced(index, &opened);
        if matches!(scope, PlacementScope::RecordSelection) {
            self.add_unreached(index, &opened, archive, capture)?;
        }
        Ok(())
    }

    fn merge_systems(
        &mut self,
        systems: Vec<SystemRead>,
        opened: &mut HashSet<usize>,
        scope: PlacementScope,
    ) -> usize {
        let mut named = 0;
        for system in systems {
            opened.extend(system.containers.iter().map(|container| container.entry));
            opened.extend(system.distinct_entries);
            self.report.deepest_external = self.report.deepest_external.max(system.deepest);
            named += system.named;
            self.counts.unreadable += system.unreadable;
            self.counts.missing += system.missing;
            self.counts.verified_missing += system.verified_missing;
            self.placement_routes_incomplete |= system.routes_incomplete;
            self.counts.malformed += system.malformed;
            self.report.containers.extend(system.report.containers);
            self.report.issues.extend(system.report.issues);
            if matches!(scope, PlacementScope::RecordSelection) {
                append_owned(&mut self.opened, system.containers);
            }
            #[cfg(test)]
            append_owned(&mut self.instances, system.instances);
            #[cfg(test)]
            append_owned(&mut self.locations, system.locations);
            #[cfg(test)]
            append_owned(&mut self.unresolved, system.unresolved);
            append_owned(&mut self.harvest_occurrences, system.harvest_occurrences);
            append_owned(&mut self.jump_endpoints, system.jump_endpoints);
            append_owned(
                &mut self.verified_missing_jump_targets,
                system.verified_missing_jump_targets,
            );
            for (record, placement) in system.placed {
                self.add(record, placement);
            }
        }
        named
    }

    /// Adds the containers below the system folder that the walk did not open, each hanging below
    /// no record.
    fn add_unreached(
        &mut self,
        index: &Index<'_>,
        opened: &HashSet<usize>,
        archive: &Archive,
        capture: &EntryCapture<'_>,
    ) -> Result<(), CatalogError> {
        for (system, index_entry) in index.system_containers() {
            if opened.contains(&index_entry) {
                continue;
            }
            let entry = index
                .entries
                .get(index_entry)
                .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
            match index.candidates(entry.path()) {
                [entry] => self.opened.push(Opened {
                    system,
                    system_entry: *entry,
                    entry: *entry,
                    under: None,
                    parent: crate::starmap_walk::OpenedParent::DirectoryFallback,
                }),
                [] => return Err(ExportAccountingError::ConflictingSourceDatum.into()),
                candidates => entry_source::record_ambiguous_outer_entries(
                    archive,
                    capture,
                    &mut self.ledger,
                    Kind::StarmapObjects,
                    None,
                    candidates,
                )?,
            }
        }
        Ok(())
    }

    /// Retains the first placement and the first pair establishing an ambiguous position.
    fn add(&mut self, record: Guid, placement: Placement) {
        let MapEntry::Occupied(held) = self.by_record.entry(record) else {
            self.by_record.insert(record, placement);
            return;
        };
        let moved = apart(held.get().position, placement.position);
        if moved {
            self.ambiguous.entry(record).or_insert_with(|| {
                let first = held.get().proof.as_ref()?;
                let second = placement.proof?;
                Some(Arc::new([first.clone(), second]))
            });
        }
        if self.report.repeated.len() < 100 {
            self.report.repeated.push(format!(
                "{record}: {} {}/{} {:?}, also {}/{} {:?}",
                if moved {
                    "left unplaced:"
                } else {
                    "same place:"
                },
                held.get().system,
                clip(&held.get().entity_name),
                held.get().position,
                placement.system,
                clip(&placement.entity_name),
                placement.position
            ));
        }
    }
}

fn append_owned<T>(rows: &mut Vec<T>, added: Vec<T>) {
    if rows.is_empty() {
        *rows = added;
    } else {
        rows.extend(added);
    }
}
