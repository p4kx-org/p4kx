// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_assembly::{EntityNode, LoadoutEntry};
use p4kx_extraction::{
    FieldOrigin, Record, RecordTree, SharedFieldOrigin, SourceUseRef, SourceUseRole, SourceValue,
    SourcedValue,
};
use schemars::JsonSchema;
use serde::Serialize;

use super::CargoAdmission;
use super::cargo_capacity_origin::{self, CapacityEvidence, CapacitySource};
use super::cargo_container::MeasuredCapacity;
use super::cargo_geometry_origin::GeometryOrigin;

#[path = "cargo_mount_source.rs"]
mod cargo_mount_source;
use crate::build::original_input;
use crate::catalog_v3::cargo_source;
use crate::loadout::ledger::Capture;
use crate::record_header_field::RecordHeaderField;
use crate::schema_fields::every_field_required;
use crate::ship_base::{Cargo, CargoByUse, CargoGrid};
use crate::{CatalogError, ExportAccountingError};
pub use cargo_mount_source::ShipCargoMountSource;

/// Cargo values and the actually reached mounts in the canonical Ship calculation.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct ShipCargoSource {
    scu: SourcedValue<f64>,
    by_use: CargoByUse,
    scu_complete: bool,
    grids_with_issue: SourcedValue<u64>,
    unresolved_loadout: bool,
    mounts: Vec<ShipCargoMountSource>,
    #[serde(skip)]
    #[schemars(skip)]
    cells: Option<Box<CargoCellInputs>>,
}

#[derive(Debug)]
pub(in crate::ship_base) struct CargoCellInputs {
    pub(in crate::ship_base) membership: SharedFieldOrigin,
    pub(in crate::ship_base) visited: usize,
    pub(in crate::ship_base) admission_attempts: Vec<SourceUseRef>,
}

impl ShipCargoSource {
    pub(in crate::ship_base) fn geometry_inputs(&self) -> Option<&CargoCellInputs> {
        self.cells.as_deref()
    }

    /// Borrows the disjoint freight, crafting and mining capacities.
    #[must_use]
    pub const fn by_use(&self) -> &CargoByUse {
        &self.by_use
    }

    /// Borrows the installed SCU total, including dedicated storage.
    #[must_use]
    pub const fn scu(&self) -> &SourcedValue<f64> {
        &self.scu
    }

    /// Returns whether each reached grid has a unique measured inventory and each cargo port resolved.
    /// An unresolved untyped port remains a Loadout diagnostic.
    #[must_use]
    pub const fn scu_complete(&self) -> bool {
        self.scu_complete
    }

    /// Borrows the number of reached grids whose capacity could not be calculated.
    #[must_use]
    pub const fn grids_with_issue(&self) -> &SourcedValue<u64> {
        &self.grids_with_issue
    }

    /// Returns whether a resolver reported an unread or undecided Loadout branch.
    #[must_use]
    pub const fn has_unresolved_loadout(&self) -> bool {
        self.unresolved_loadout
    }

    /// Borrows the reached mounts in default Loadout traversal order.
    #[must_use]
    pub fn mounts(&self) -> &[ShipCargoMountSource] {
        &self.mounts
    }
}

pub(crate) struct Observation<'read, 'source> {
    capture: &'read Capture<'source>,
    mounts: Vec<ShipCargoMountSource>,
    admissions: Vec<FieldOrigin>,
    admission_attempts: Vec<SourceUseRef>,
    cells_visited: usize,
    error: Option<CatalogError>,
    root: Option<SourcedValue<u32>>,
    unresolved_loadout: bool,
    unresolved_cargo: bool,
}

impl<'read, 'source> Observation<'read, 'source> {
    pub(crate) const fn new(capture: &'read Capture<'source>) -> Self {
        Self {
            capture,
            mounts: Vec::new(),
            admissions: Vec::new(),
            admission_attempts: Vec::new(),
            cells_visited: 0,
            error: None,
            root: None,
            unresolved_loadout: false,
            unresolved_cargo: false,
        }
    }

    pub(crate) fn loadout(
        &mut self,
        record: &Record<'_>,
        root: &EntityNode,
        entries: &[LoadoutEntry<'_>],
    ) {
        match self.root_index(record, root) {
            Ok(index) => self.root = Some(index),
            Err(error) => self.error = Some(error),
        }
        (self.unresolved_loadout, self.unresolved_cargo) = unresolved_ports(root, entries);
    }

    fn root_index(
        &self,
        record: &Record<'_>,
        root: &EntityNode,
    ) -> Result<SourcedValue<u32>, CatalogError> {
        if root.record_index() != Some(record.index()) || root.guid() != record.guid() {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let (input, _) = self.capture.cargo_context()?;
        input.record_context(record)?.header_selector(
            RecordHeaderField::RecordIndex,
            SourceValue::Present(record.index()),
        )
    }

    pub(super) const fn capture(&self) -> &'read Capture<'source> {
        self.capture
    }

    pub(super) const fn note_cell_fold(&mut self, visited: usize) {
        self.cells_visited = visited;
    }

    pub(super) fn admission(&mut self, node: &EntityNode, admission: CargoAdmission) {
        if self.error.is_none()
            && let Err(error) = self.capture_admission(node, admission)
        {
            self.error = Some(error);
        }
    }

    fn capture_admission(
        &mut self,
        node: &EntityNode,
        admission: CargoAdmission,
    ) -> Result<(), CatalogError> {
        admission.observe(self.capture, node, &mut self.admissions)?;
        if node.is_expanded() {
            let index = node
                .record_index()
                .ok_or(ExportAccountingError::UnobservedFailure)?;
            self.admissions
                .push(self.capture.cargo_port_inventory(index)?);
        }
        if matches!(admission, CargoAdmission::Grid)
            && let Some(inventory) = node.inventory_container()
        {
            let (input, _) = self.capture.cargo_context()?;
            self.unresolved_cargo |= input.forge().records_by_guid(inventory).nth(1).is_some();
        }
        if self.capture.observes_standalone_loadout() && !matches!(admission, CargoAdmission::Grid)
        {
            let index = node
                .record_index()
                .ok_or(ExportAccountingError::UnobservedFailure)?;
            self.admission_attempts
                .extend(self.capture.cargo_type_attempts(index)?);
        }
        Ok(())
    }

    pub(super) fn mount(
        &mut self,
        owner: &EntityNode,
        entry: &LoadoutEntry<'_>,
        node: &EntityNode,
        grid: &CargoGrid,
        capacity: Option<&CapacitySource>,
    ) {
        if self.error.is_some() {
            return;
        }
        let mount = self
            .root
            .as_ref()
            .ok_or(ExportAccountingError::UnobservedFailure)
            .map_err(CatalogError::from)
            .and_then(|root| {
                cargo_mount_source::capture(self.capture, root, owner, entry, node, grid, capacity)
            });
        match mount {
            Ok(mount) => self.mounts.push(mount),
            Err(error) => self.error = Some(error),
        }
    }

    fn root_membership(&self, comparisons: &FieldOrigin) -> Result<FieldOrigin, CatalogError> {
        let (input, _) = self.capture.cargo_context()?;
        let root = self
            .root
            .as_ref()
            .ok_or(ExportAccountingError::UnobservedFailure)?;
        let root_index = root
            .value()
            .copied()
            .ok_or(ExportAccountingError::UnobservedFailure)?;
        let inventory = self.capture.cargo_port_inventory(root_index)?;
        Ok(input.origins().uses.origin_with_origins(
            [comparisons, root.origin(), &inventory],
            !self.unresolved_loadout && !self.unresolved_cargo,
        )?)
    }

    pub(crate) fn finish(
        self,
        cargo: &Cargo,
        membership: &FieldOrigin,
    ) -> Result<ShipCargoSource, CatalogError> {
        if let Some(error) = self.error {
            return Err(error);
        }
        if cargo.grids.len() != self.mounts.len() {
            return Err(ExportAccountingError::UnobservedFailure.into());
        }
        let (input, _) = self.capture.cargo_context()?;
        let uses = &input.origins().uses;
        let root = self.root_membership(membership)?;
        let membership =
            uses.shared_origin_with_origins(std::iter::once(&root).chain(&self.admissions), true)?;
        drop((root, self.admissions));
        let capacities = self.mounts.iter().flat_map(|mount| {
            [
                mount.attachment.target_record_index().origin(),
                mount.storage.origin(),
                mount.inventory_record_index.origin(),
                mount.capacity_scu.origin(),
            ]
        });
        let issue_count = u64::try_from(cargo.grids_with_issue)
            .map_err(|_| ExportAccountingError::CounterOverflow)?;
        let installed = uses.origin_with_shared_origins(&membership, capacities.clone(), true)?;
        let grids_with_issue =
            uses.value_with_origins(SourceValue::Present(issue_count), &[&installed])?;
        let scu = match cargo.scu {
            Some(amount) => grids_with_issue.map_ref(|_| amount),
            None => {
                uses.value_with_origins(SourceValue::Unreadable, &[grids_with_issue.origin()])?
            }
        };
        let scu_complete = cargo.scu.is_some() && issue_count == 0 && !self.unresolved_cargo;
        let purposes = self.mounts.iter().map(|mount| mount.purpose().origin());
        let split =
            uses.origin_with_shared_origins(&membership, capacities.chain(purposes), true)?;
        let by_use = CargoByUse::collect(uses, &split, scu_complete, &self.mounts)?;
        let cells = self.capture.observes_standalone_loadout().then(|| {
            Box::new(CargoCellInputs {
                membership,
                visited: self.cells_visited,
                admission_attempts: self.admission_attempts,
            })
        });
        Ok(ShipCargoSource {
            scu_complete,
            by_use,
            scu,
            grids_with_issue,
            mounts: self.mounts,
            cells,
            unresolved_loadout: self.unresolved_loadout,
        })
    }
}

pub(super) fn unresolved_ports(root: &EntityNode, entries: &[LoadoutEntry<'_>]) -> (bool, bool) {
    let mut loadout = unresolved(root);
    let mut cargo = loadout;
    for entry in entries {
        if entry.entity().is_none_or(unresolved) {
            loadout = true;
            cargo |= entry.entity().is_some() || declared_cargo_port(entry);
        }
    }
    (loadout, cargo)
}

fn unresolved(node: &EntityNode) -> bool {
    !node.issues().is_empty() || !node.notes().is_empty()
}

fn declared_cargo_port(entry: &LoadoutEntry<'_>) -> bool {
    entry.port().constraints().is_some_and(|constraints| {
        constraints.types().iter().any(|kind| {
            cargo_source::is_grid(kind.name()) || kind.name().eq_ignore_ascii_case("Cargo")
        })
    })
}

pub(super) fn capacity<'source>(
    capture: &Capture<'source>,
    record: &Record<'source>,
    tree: &RecordTree<'source>,
) -> Option<(MeasuredCapacity<'source>, CapacitySource)> {
    let result = capture.cargo_context().and_then(|(input, cancel)| {
        cargo_capacity_origin::read(
            input,
            record,
            tree,
            cancel,
            capture.observes_standalone_loadout(),
        )
    });
    match result {
        Ok(source) => Some(source),
        Err(error) => {
            capture.record_error(error);
            None
        }
    }
}

pub(super) fn unreadable(capture: &Capture<'_>, record: &Record<'_>) -> Option<CapacitySource> {
    let result = (|| {
        let (input, _) = capture.cargo_context()?;
        let context = input.record_context(record)?;
        let chosen =
            context.observe_header(RecordHeaderField::RecordIndex, SourceUseRole::Selector)?;
        let standalone = if capture.observes_standalone_loadout() {
            let attempted = input.origins().dataforge.at(
                original_input::record_body_location(record.index()),
                SourceUseRole::Attempted,
            )?;
            Some(Arc::new(CapacityEvidence::ReadAttempt(
                attempted.reference().clone(),
            )))
        } else {
            None
        };
        Ok(CapacitySource {
            storage: None,
            record_index: context.header_selector(
                RecordHeaderField::RecordIndex,
                SourceValue::Present(record.index()),
            )?,
            origin: input.origins().uses.origin(&[chosen], false),
            standalone,
        })
    })();
    match result {
        Ok(source) => Some(source),
        Err(error) => {
            capture.record_error(error);
            None
        }
    }
}
