// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use p4kx_extraction::{Archive, CancelToken, EvidenceMode, Guid, SourceUse, SourcedValue};

use crate::catalog_queries::starmap::ContainerPlacementRowCounts;
use crate::catalog_read::original::{AuthoredEntryPath, EntryCapture, PhysicalEntryRef};
use crate::catalog_rows::spool::RowSpoolWriter;
use crate::container_read::SocLookup;
use crate::harvest_locations::HarvestSurvey;
use crate::starmap_containers::Limits;
use crate::starmap_containers::instance::ContainerInstance;
use crate::starmap_containers::jump_class::JumpEndpointRecords;
use crate::starmap_containers::jump_endpoint::JumpEndpoint;
use crate::starmap_containers::location_instance::LocationInstance;
use crate::starmap_containers::proof::{PlacementProof, PlacementStep};
use crate::starmap_containers::terrain::Radius;
use crate::starmap_containers::unresolved::UnresolvedContainerLink;
use crate::starmap_index::Index;
use crate::starmap_parse::{Body, Child};
use crate::starmap_report::{Placement, StarmapReport};
use crate::starmap_transform::Transform;
use crate::starmap_xml::AuthoredPose;
use crate::{CatalogError, ExportAccountingError, HealthText};

#[path = "starmap_walk_frames.rs"]
mod frames;

#[path = "starmap_walk_location.rs"]
mod location;

#[path = "starmap_walk_unresolved.rs"]
mod unresolved;

#[path = "starmap_walk_jump.rs"]
mod jump;

#[path = "starmap_walk_report.rs"]
mod report;

#[path = "starmap_walk_run.rs"]
mod run;

#[derive(Default)]
pub(crate) struct SystemRead {
    pub(crate) placed: Vec<(Guid, Placement)>,
    pub(crate) unreadable: usize,
    pub(crate) missing: usize,
    pub(crate) verified_missing: usize,
    pub(crate) malformed: usize,
    pub(crate) routes_incomplete: bool,
    pub(crate) placement_budget_exhausted: bool,
    pub(crate) visited_container_rows: ContainerPlacementRowCounts,
    pub(crate) named: usize,
    pub(crate) deepest: usize,
    pub(crate) report: StarmapReport,
    pub(crate) containers: Vec<Opened>,
    pub(crate) harvest_occurrences: Vec<HarvestOccurrence>,
    pub(crate) distinct_entries: HashSet<usize>,
    #[cfg(test)]
    pub(crate) instances: Vec<ContainerInstance>,
    #[cfg(test)]
    pub(crate) locations: Vec<LocationInstance>,
    #[cfg(test)]
    pub(crate) unresolved: Vec<UnresolvedContainerLink>,
    pub(crate) jump_endpoints: Vec<JumpEndpoint>,
    pub(crate) verified_missing_jump_targets: Vec<HealthText>,
    pub(crate) location_physics: crate::location_physics::GridObservations,
}

#[path = "starmap_opened_parent.rs"]
mod opened_parent;
pub(crate) use opened_parent::OpenedParent;

/// A container the walk opened and the starmap record it hangs below.
#[derive(Debug, Clone)]
pub(crate) struct Opened {
    pub(crate) system: Arc<str>,
    /// The original root directory slot that supplied the system folder.
    pub(crate) system_entry: usize,
    pub(crate) entry: usize,
    pub(crate) under: Option<Guid>,
    pub(crate) parent: OpenedParent,
}

#[cfg(test)]
impl Opened {
    pub(crate) fn key(&self) -> (&str, usize, usize, Option<Guid>) {
        (&self.system, self.system_entry, self.entry, self.under)
    }
}

/// A reached container and its detached original route.
#[derive(Debug)]
pub(crate) struct HarvestOccurrence {
    pub(crate) opened: Opened,
    pub(crate) root_entry: u32,
    pub(crate) root_reference: PhysicalEntryRef,
    pub(crate) root_inputs: Arc<[SourceUse]>,
    pub(crate) parent_route: Option<Arc<PlacementStep>>,
    pub(crate) declared: Option<AuthoredEntryPath>,
    pub(crate) route: Option<Arc<PlacementStep>>,
}

#[derive(Clone)]
struct WalkPath {
    transform: Transform,
    under: Option<Guid>,
    external: usize,
    route: Option<Arc<PlacementStep>>,
    parent_instance: Option<Arc<PlacementStep>>,
    parent_location: Option<Arc<PlacementStep>>,
    local: Option<AuthoredPose>,
    via: Option<AuthoredEntryPath>,
}

impl WalkPath {
    const ROOT: Self = Self {
        transform: Transform::IDENTITY,
        under: None,
        external: 0,
        route: None,
        parent_instance: None,
        parent_location: None,
        local: None,
        via: None,
    };

    fn child(&self, child: &Child, pose: Option<AuthoredPose>, transform: Transform) -> Self {
        let route = child.origins().map(|origins| {
            Arc::new(PlacementStep {
                preceding: self.route.clone(),
                via: self.via.clone(),
                child: Arc::clone(origins),
                has_record: child.record.is_some(),
            })
        });
        Self {
            transform,
            under: child.record.or(self.under),
            external: self.external,
            route,
            parent_instance: self.parent_instance.clone(),
            parent_location: self.parent_location.clone(),
            local: pose,
            via: None,
        }
    }

    fn external(&self, via: &AuthoredEntryPath) -> Self {
        Self {
            external: self.external + 1,
            via: self.route.as_ref().map(|_| via.clone()),
            ..self.clone()
        }
    }

    fn within_container(&self) -> Self {
        Self {
            parent_instance: self.route.clone(),
            ..self.clone()
        }
    }
}

#[path = "starmap_walk_selection.rs"]
mod selection;
pub(crate) use selection::{PlacementTable, SelectedPlacementRows};

#[derive(Clone, Copy)]
pub(crate) enum ObjectSelection<'records> {
    Records(&'records [Guid]),
    Loot(&'records [Guid]),
}

impl ObjectSelection<'_> {
    fn matches(self, guid: Guid) -> bool {
        match self {
            Self::Records(records) | Self::Loot(records) => records.binary_search(&guid).is_ok(),
        }
    }
}

pub(crate) trait ContainerPlacementSink {
    fn instance(&mut self, row: &ContainerInstance) -> Result<(), CatalogError>;
    fn unresolved(&mut self, row: &UnresolvedContainerLink) -> Result<(), CatalogError>;
}

pub(crate) enum PlacementRows<'writer> {
    Spool {
        containers: &'writer mut RowSpoolWriter,
        locations: &'writer mut RowSpoolWriter,
        unresolved: &'writer mut RowSpoolWriter,
    },
    #[cfg(test)]
    Typed,
    Harvest(&'writer HarvestSurvey<'writer>),
    Selected(&'writer mut SelectedPlacementRows),
    ContainerVisitor(&'writer mut dyn ContainerPlacementSink),
    LocationVisitor(&'writer mut dyn FnMut(&LocationInstance) -> Result<(), CatalogError>),
    OpenedContainers,
    Object(ObjectSelection<'writer>),
    ShopNames(&'writer [Guid]),
}

impl PlacementRows<'_> {
    fn includes_container(&self, route: Option<&PlacementStep>) -> bool {
        match self {
            Self::Selected(rows) => {
                matches!(rows.table, PlacementTable::Containers) && rows.matches(route)
            }
            Self::LocationVisitor(_)
            | Self::Harvest(_)
            | Self::OpenedContainers
            | Self::Object(_)
            | Self::ShopNames(_) => false,
            Self::Spool { .. } | Self::ContainerVisitor(_) => true,
            #[cfg(test)]
            Self::Typed => true,
        }
    }

    fn records_object(&self, guid: Guid) -> bool {
        match self {
            Self::Object(selection) => selection.matches(guid),
            Self::ShopNames(guids) => guids.binary_search(&guid).is_ok(),
            Self::Selected(_)
            | Self::OpenedContainers
            | Self::ContainerVisitor(_)
            | Self::LocationVisitor(_) => false,
            Self::Spool { .. } | Self::Harvest(_) => true,
            #[cfg(test)]
            Self::Typed => true,
        }
    }
}

/// The walk through one star system, over containers that are already parsed.
pub(crate) struct System<'a, 'writer> {
    archive: &'a Archive,
    index: &'a Index<'a>,
    bodies: &'a HashMap<usize, Body>,
    cancel: Option<&'a CancelToken>,
    name: Arc<str>,
    name_cell: SourcedValue<HealthText>,
    root: Arc<[SourceUse]>,
    root_slot: usize,
    root_entry: u32,
    root_reference: PhysicalEntryRef,
    capture: &'a EntryCapture<'a>,
    endpoints: Option<&'a JumpEndpointRecords>,
    read: SystemRead,
    rows: PlacementRows<'writer>,
    limits: Limits,
    budget: Option<usize>,
    open: HashSet<usize>,
    seen: [usize; 3],
}

impl System<'_, '_> {
    /// Counts a Child, or a limit, that left objects without a position, and reports it.
    fn skipped(&mut self, line: &str) {
        self.read.malformed += 1;
        self.issue(line);
    }

    fn skip_route(&mut self, line: &str) {
        self.read.routes_incomplete = true;
        self.skipped(line);
    }

    const fn note_blocked_descendants(&mut self, child: &Child) {
        self.read.routes_incomplete |=
            child.external.is_some() || !child.below.children.is_empty() || child.below.truncated;
    }

    /// Notes that the container at `entry`, `external` containers below the system container,
    /// was opened and hangs below the record `under`.
    fn opened(
        &mut self,
        entry: usize,
        path: &WalkPath,
        soc_lookup: SocLookup,
    ) -> Result<(), CatalogError> {
        self.read.deepest = self.read.deepest.max(path.external);
        // A pure object lookup needs only physical membership for the unreferenced report.
        if matches!(
            self.rows,
            PlacementRows::Object(ObjectSelection::Records(_))
        ) && self.endpoints.is_none()
        {
            self.read.distinct_entries.insert(entry);
            return Ok(());
        }
        let opened = Opened {
            system: Arc::clone(&self.name),
            system_entry: self.root_slot,
            entry,
            under: path.under,
            parent: match &self.rows {
                PlacementRows::Spool { .. } | PlacementRows::Object(ObjectSelection::Loot(_)) => {
                    OpenedParent::from_path(path)
                }
                #[cfg(test)]
                PlacementRows::Typed => OpenedParent::from_path(path),
                _ => OpenedParent::Unobserved,
            },
        };
        if let PlacementRows::Harvest(harvest) = &self.rows {
            self.read.distinct_entries.insert(entry);
            if harvest
                .probe(self.archive, entry, self.capture, self.cancel, soc_lookup)?
                .is_some()
            {
                self.read.harvest_occurrences.push(HarvestOccurrence {
                    opened: opened.clone(),
                    root_entry: self.root_entry,
                    root_reference: self.root_reference.clone(),
                    root_inputs: Arc::clone(&self.root),
                    parent_route: path.parent_instance.clone(),
                    declared: path.via.clone(),
                    route: path.route.clone(),
                });
                self.read.containers.push(opened);
            }
        } else if !matches!(
            &self.rows,
            PlacementRows::Selected(_)
                | PlacementRows::ContainerVisitor(_)
                | PlacementRows::LocationVisitor(_)
        ) {
            self.read.containers.push(opened);
        }
        Ok(())
    }

    fn note(
        &mut self,
        child: &Child,
        path: &WalkPath,
        under: Option<Guid>,
    ) -> Result<(), CatalogError> {
        let Some(record) = child.record else {
            return Ok(());
        };
        if !self.rows.records_object(record) {
            return Ok(());
        }
        self.seen[1] = self.seen[1]
            .checked_add(1)
            .ok_or(ExportAccountingError::CounterOverflow)?;
        let mode = self.capture.source_uses().evidence_mode();
        let values = mode == EvidenceMode::ValuesOnly;
        let radius = if values
            && matches!(
                self.rows,
                PlacementRows::Harvest(_) | PlacementRows::ShopNames(_)
            ) {
            Radius::ABSENT
        } else {
            Radius::resolve(child, self.archive, self.index, self.bodies, mode)?
        };
        let proof = if values
            && self.endpoints.is_none()
            && matches!(
                self.rows,
                PlacementRows::Object(ObjectSelection::Records(_))
            ) {
            None
        } else {
            let last = path
                .route
                .as_ref()
                .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
            Some(PlacementProof {
                root: Arc::clone(&self.root),
                last: Arc::clone(last),
                radius: radius.proof,
            })
        };
        self.read.placed.push((
            record,
            Placement {
                system: Arc::clone(&self.name),
                position: path.transform.position,
                entity_name: child.shared_entity_name().cloned().unwrap_or_default(),
                placed_under: under,
                planet_radius: radius.value,
                proof,
            },
        ));
        Ok(())
    }
}
