// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_assembly::{EntityNode, LoadoutEntry};
use p4kx_extraction::{
    FieldOrigin, Record, RecordTree, SourceUseRef, SourceUseRole, SourceUses, SourceValue,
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
use crate::catalog_v3::resource_network_placements::LoadoutPosition;
use crate::loadout::ledger::Capture;
use crate::record_header_field::RecordHeaderField;
use crate::schema_fields::every_field_required;
use crate::ship_base::{Cargo, CargoGrid};
use crate::{CatalogError, ExportAccountingError};
pub use cargo_mount_source::ShipCargoMountSource;
use cargo_mount_source::{StandaloneCargoMount, UnavailableCargoOrigins};

/// Cargo values and the actually reached mounts in the canonical Ship calculation.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct ShipCargoSource {
    scu: SourcedValue<f64>,
    grids_with_issue: SourcedValue<u64>,
    unresolved_loadout: bool,
    mounts: Vec<ShipCargoMountSource>,
    #[serde(skip)]
    #[schemars(skip)]
    cells: Option<Box<CargoCellInputs>>,
}

#[derive(Debug)]
pub(in crate::ship_base) struct CargoCellInputs {
    pub(in crate::ship_base) membership: FieldOrigin,
    pub(in crate::ship_base) visited: usize,
    pub(in crate::ship_base) admission_attempts: Vec<SourceUseRef>,
}

impl ShipCargoSource {
    pub(in crate::ship_base) fn geometry_inputs(&self) -> Option<&CargoCellInputs> {
        self.cells.as_deref()
    }

    /// Borrows the known SCU total and its observed positive contributors.
    #[must_use]
    pub const fn scu(&self) -> &SourcedValue<f64> {
        &self.scu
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
        let unresolved = |node: &EntityNode| !node.issues().is_empty() || !node.notes().is_empty();
        self.unresolved_loadout = unresolved(root)
            || entries
                .iter()
                .any(|entry| entry.entity().is_none_or(unresolved));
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
            .and_then(|root| capture_mount(self.capture, root, entry, node, grid, capacity));
        match mount {
            Ok(mount) => self.mounts.push(mount),
            Err(error) => self.error = Some(error),
        }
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
        let cells = if self.capture.observes_standalone_loadout() {
            let root = self
                .root
                .as_ref()
                .ok_or(ExportAccountingError::UnobservedFailure)?;
            let membership = uses.origin_with_origins(
                [membership, root.origin()]
                    .into_iter()
                    .chain(self.admissions.iter()),
                true,
            )?;
            Some(Box::new(CargoCellInputs {
                membership,
                visited: self.cells_visited,
                admission_attempts: self.admission_attempts,
            }))
        } else {
            None
        };
        let mut origins = vec![membership];
        origins.extend(&self.admissions);
        for mount in &self.mounts {
            origins.extend([
                mount.attachment.target_record_index().origin(),
                mount.storage.origin(),
                mount.capacity_scu.origin(),
            ]);
        }
        let scu = uses.value_with_origins(
            cargo
                .scu
                .map_or(SourceValue::Unreadable, SourceValue::Present),
            &origins,
        )?;
        let issue_count = u64::try_from(cargo.grids_with_issue)
            .map_err(|_| ExportAccountingError::CounterOverflow)?;
        let grids_with_issue =
            uses.value_with_origins(SourceValue::Present(issue_count), &origins)?;
        Ok(ShipCargoSource {
            scu,
            grids_with_issue,
            mounts: self.mounts,
            cells,
            unresolved_loadout: self.unresolved_loadout,
        })
    }
}

fn capture_mount(
    capture: &Capture<'_>,
    root: &SourcedValue<u32>,
    entry: &LoadoutEntry<'_>,
    node: &EntityNode,
    grid: &CargoGrid,
    capacity: Option<&CapacitySource>,
) -> Result<ShipCargoMountSource, CatalogError> {
    let record_index = node
        .record_index()
        .ok_or(ExportAccountingError::UnobservedFailure)?;
    let (attachment, _) =
        capture.attachment_identity(node.guid(), record_index, node.attachment_target())?;
    let storage = capture.cargo_storage(node, record_index, root.origin())?;
    let (input, _) = capture.cargo_context()?;
    let uses = &input.origins().uses;
    let position = mount_position(uses, root, entry, attachment.target_record_index().origin())?;
    let state = grid
        .scu
        .map_or(SourceValue::Unreadable, SourceValue::Present);
    let capacity_scu = if let Some(capacity) = capacity {
        uses.value_with_origins(state, &[&capacity.origin])?
    } else {
        if grid.scu.is_some() {
            return Err(ExportAccountingError::UnobservedFailure.into());
        }
        uses.value(state, &[], false)
    };
    let standalone = if let Some(storage_proof) = storage.standalone {
        let unavailable = match storage_proof.reference {
            Some(reference) => UnavailableCargoOrigins::observe(
                input,
                capacity,
                &reference.guid,
                reference.missing_target.as_ref(),
            )?,
            None => None,
        };
        Some(Box::new(StandaloneCargoMount {
            container: storage_proof.container,
            capacity: capacity.and_then(|source| source.standalone.clone()),
            unavailable,
            storage_attempts: storage.attempts,
            admission_attempts: capture.cargo_type_attempts(record_index)?,
        }))
    } else {
        None
    };
    Ok(ShipCargoMountSource {
        port_path: entry.path().to_owned(),
        position,
        attachment,
        storage: storage.lookup,
        standalone,
        inventory_record_index: capacity.map_or_else(
            || uses.value(SourceValue::Absent, &[], false),
            |source| source.record_index.clone(),
        ),
        capacity_scu,
    })
}

fn mount_position(
    uses: &SourceUses,
    root: &SourcedValue<u32>,
    entry: &LoadoutEntry<'_>,
    target: &FieldOrigin,
) -> Result<SourcedValue<LoadoutPosition>, CatalogError> {
    let root_index = root
        .value()
        .copied()
        .ok_or(ExportAccountingError::UnobservedFailure)?;
    let ordinals = entry
        .port_ordinals()
        .ok_or(ExportAccountingError::UnobservedFailure)?;
    let position = LoadoutPosition::from_port_ordinals(root_index, ordinals)?;
    let incomplete_ancestors = uses.origin(&[], false);
    Ok(uses.value_with_origins(
        SourceValue::Present(position),
        &[root.origin(), target, &incomplete_ancestors],
    )?)
}

pub(super) fn capacity<'source>(
    capture: &Capture<'_>,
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
