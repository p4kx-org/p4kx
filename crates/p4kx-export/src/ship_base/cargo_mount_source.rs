// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_assembly::{Attachment, EntityNode, LoadoutEntry, PortNode};
use p4kx_extraction::{
    FieldOrigin, SourceUse, SourceUseRef, SourceUseRole, SourceUses, SourceValue, SourceValueState,
    SourcedValue,
};
use schemars::JsonSchema;
use serde::Serialize;

use super::{CapacityEvidence, CapacitySource, GeometryOrigin};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_v3::resource_network_placements::LoadoutPosition;
use crate::guid_text::CatalogGuid;
use crate::loadout::alignment::AttachmentIdentity;
use crate::loadout::ledger::Capture;
use crate::record_header_field::RecordHeaderField;
use crate::schema_fields::every_field_required;
use crate::ship_base::cargo::cargo_geometry_origin::DimensionsOrigin;
use crate::ship_base::{CargoGrid, CargoPurpose};
use crate::{CatalogError, ExportAccountingError};

/// A physical contributing attachment and its selected inventory capacity operands.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct ShipCargoMountSource {
    #[serde(skip)]
    #[schemars(skip)]
    pub(super) port_path: String,
    pub(super) position: SourcedValue<LoadoutPosition>,
    pub(super) attachment: AttachmentIdentity,
    pub(super) storage: SourcedValue<CatalogGuid>,
    #[serde(skip)]
    #[schemars(skip)]
    pub(super) standalone: Option<Box<StandaloneCargoMount>>,
    pub(super) inventory_record_index: SourcedValue<u32>,
    pub(super) capacity_scu: SourcedValue<f64>,
    purpose: SourcedValue<CargoPurpose>,
}

#[derive(Debug)]
pub(super) struct StandaloneCargoMount {
    pub(super) container: FieldOrigin,
    pub(super) capacity: Option<Arc<CapacityEvidence>>,
    pub(super) unavailable: Option<Box<UnavailableCargoOrigins>>,
    pub(super) storage_attempts: Vec<SourceUseRef>,
    pub(super) admission_attempts: Vec<SourceUseRef>,
}

#[derive(Debug)]
pub(in crate::ship_base) struct UnavailableCargoOrigins {
    pub(in crate::ship_base) source: FieldOrigin,
    pub(in crate::ship_base) issue: FieldOrigin,
}

impl UnavailableCargoOrigins {
    pub(super) fn observe(
        input: &OriginalCatalogInput<'_, '_>,
        capacity: Option<&CapacitySource>,
        reference: &SourceUse,
        missing_target: Option<&FieldOrigin>,
    ) -> Result<Option<Box<Self>>, CatalogError> {
        let source = if let Some(capacity) = capacity {
            if !matches!(
                capacity.standalone.as_deref(),
                Some(CapacityEvidence::ReadAttempt(_))
            ) {
                return Ok(None);
            }
            &capacity.origin
        } else {
            missing_target.ok_or(ExportAccountingError::UnobservedFailure)?
        };
        let observed = input
            .origins()
            .dataforge
            .at_observed_location(reference, SourceUseRole::Conversion)?;
        let uses = &input.origins().uses;
        let label = uses.origin(&[observed], true);
        Ok(Some(Box::new(Self {
            source: source.clone(),
            issue: uses.origin_with_origins([source, &label], true)?,
        })))
    }
}

#[derive(Default)]
pub(in crate::ship_base) struct CargoReadAttempts<'read> {
    pub(in crate::ship_base) capacity: &'read [SourceUseRef],
    pub(in crate::ship_base) geometry: &'read [SourceUseRef],
}

impl ShipCargoMountSource {
    /// Borrows the storage role of this physical mount.
    #[must_use]
    pub const fn purpose(&self) -> &SourcedValue<CargoPurpose> {
        &self.purpose
    }

    /// Borrows the resolved Loadout port path for this occurrence.
    #[must_use]
    pub fn port_path(&self) -> &str {
        &self.port_path
    }

    /// Borrows the resolved physical Loadout and its nested port position.
    #[must_use]
    pub const fn position(&self) -> &SourcedValue<LoadoutPosition> {
        &self.position
    }

    /// Borrows the selected physical attachment and its original choice.
    #[must_use]
    pub const fn attachment(&self) -> &AttachmentIdentity {
        &self.attachment
    }

    /// Borrows the authored `InventoryContainer` reference selected on the attachment.
    #[must_use]
    pub const fn storage(&self) -> &SourcedValue<CatalogGuid> {
        &self.storage
    }

    pub(crate) fn container_origin(&self) -> Option<&FieldOrigin> {
        self.standalone.as_ref().map(|origin| &origin.container)
    }

    pub(in crate::ship_base) fn read_attempts(&self) -> CargoReadAttempts<'_> {
        let Some(capacity) = self
            .standalone
            .as_ref()
            .and_then(|mount| mount.capacity.as_deref())
        else {
            return CargoReadAttempts::default();
        };
        match capacity {
            CapacityEvidence::ReadAttempt(attempt) => CargoReadAttempts {
                capacity: std::slice::from_ref(attempt),
                geometry: std::slice::from_ref(attempt),
            },
            CapacityEvidence::Geometry(geometry) => {
                let geometry_attempts: &[SourceUseRef] = match &geometry.dimensions {
                    DimensionsOrigin::Unavailable {
                        uses_capacity_attempts: true,
                        ..
                    } => &geometry.read_attempts,
                    _ => &[],
                };
                CargoReadAttempts {
                    capacity: &geometry.read_attempts,
                    geometry: geometry_attempts,
                }
            }
        }
    }

    pub(in crate::ship_base) fn storage_attempts(&self) -> &[SourceUseRef] {
        self.standalone
            .as_ref()
            .map_or(&[], |mount| mount.storage_attempts.as_slice())
    }

    pub(in crate::ship_base) fn admission_attempts(&self) -> &[SourceUseRef] {
        self.standalone
            .as_ref()
            .map_or(&[], |mount| mount.admission_attempts.as_slice())
    }

    pub(in crate::ship_base) fn unavailable(&self) -> Option<&UnavailableCargoOrigins> {
        self.standalone.as_ref()?.unavailable.as_deref()
    }

    pub(in crate::ship_base) fn geometry(&self) -> Option<&GeometryOrigin> {
        match self.standalone.as_ref()?.capacity.as_deref()? {
            CapacityEvidence::Geometry(geometry) => Some(geometry),
            CapacityEvidence::ReadAttempt(_) => None,
        }
    }

    /// Borrows the first physical inventory Record selected by the canonical calculation.
    #[must_use]
    pub const fn inventory_record_index(&self) -> &SourcedValue<u32> {
        &self.inventory_record_index
    }

    /// Borrows the grid capacity and its exact capacity operands.
    #[must_use]
    pub const fn capacity_scu(&self) -> &SourcedValue<f64> {
        &self.capacity_scu
    }
}

pub(super) fn capture(
    capture: &Capture<'_>,
    root: &SourcedValue<u32>,
    owner: &EntityNode,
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
    let position = mount_position(
        capture,
        root,
        owner,
        entry,
        attachment.target_record_index().origin(),
    )?;
    let capacity_scu = mount_capacity(uses, grid, capacity)?;
    let purpose = mount_purpose(
        input,
        node,
        record_index,
        attachment.target_record_index().origin(),
        &storage.mining_only,
        storage.lookup.origin(),
        capacity,
    )?;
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
        purpose,
    })
}

fn mount_capacity(
    uses: &SourceUses,
    grid: &CargoGrid,
    capacity: Option<&CapacitySource>,
) -> Result<SourcedValue<f64>, CatalogError> {
    let state = grid
        .scu
        .map_or(SourceValue::Unreadable, SourceValue::Present);
    if let Some(capacity) = capacity {
        return Ok(uses.value_with_origins(state, &[&capacity.origin])?);
    }
    if grid.scu.is_some() {
        return Err(ExportAccountingError::UnobservedFailure.into());
    }
    Ok(uses.value(state, &[], false))
}

fn mount_purpose(
    input: &OriginalCatalogInput<'_, '_>,
    node: &EntityNode,
    record_index: u32,
    target: &FieldOrigin,
    flag: &SourcedValue<bool>,
    storage: &FieldOrigin,
    capacity: Option<&CapacitySource>,
) -> Result<SourcedValue<CargoPurpose>, CatalogError> {
    let uses = &input.origins().uses;
    let record = input
        .forge()
        .record(record_index)
        .ok_or(ExportAccountingError::UnobservedFailure)?;
    let header = input
        .record_context(&record)?
        .observe_header(RecordHeaderField::RecordName, SourceUseRole::Selector)?;
    let class = uses.origin(&[header], true);
    let mut operands = vec![&class, target, flag.origin(), storage];
    let Some(source) = capacity else {
        return Ok(uses.value_with_origins(SourceValue::Unreadable, &operands)?);
    };
    operands.push(source.record_index.origin());
    let Some(selection) = &source.storage else {
        return Ok(uses.value_with_origins(SourceValue::Unreadable, &operands)?);
    };
    operands.push(&selection.identity);
    let Some(policy) = &selection.ordinary else {
        return Ok(uses.value_with_origins(SourceValue::Unreadable, &operands)?);
    };
    let mining = if flag.state() == SourceValueState::Absent {
        operands.push(policy.origin());
        (policy.value() == Some(&true)).then_some(false)
    } else {
        flag.value().copied()
    };
    Ok(uses.value_with_origins(CargoPurpose::classify(node.class_name(), mining), &operands)?)
}

fn position_port<'a>(
    capture: &Capture<'_>,
    siblings: &'a [PortNode],
    ordinal: usize,
) -> Result<(&'a PortNode, FieldOrigin), CatalogError> {
    let prefix = siblings
        .get(..=ordinal)
        .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
    let port = prefix
        .last()
        .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
    let mut selectors = Vec::new();
    let mut complete = true;
    for (index, slot) in prefix.iter().enumerate() {
        let from_file = slot
            .origin()
            .is_some_and(p4kx_assembly::LoadoutOrigin::is_file);
        if index != ordinal && !from_file {
            continue;
        }
        // XML names prove contributions even when the full inherited order is unknown.
        let Some(proof) = capture.port_name_proof(slot.name(), slot.name_proof())? else {
            complete = false;
            continue;
        };
        let (inputs, known) = proof.selector_inputs()?;
        complete &= known && !from_file;
        selectors.extend(inputs);
    }
    let (input, _) = capture.cargo_context()?;
    Ok((port, input.origins().uses.origin(&selectors, complete)))
}

fn mount_position(
    capture: &Capture<'_>,
    root: &SourcedValue<u32>,
    owner: &EntityNode,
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
    let (input, cancel) = capture.cargo_context()?;
    let uses = &input.origins().uses;
    let mut siblings = owner.ports();
    let inventory = capture.cargo_port_inventory(root_index)?;
    let mut route = uses.origin_with_origins(
        [root.origin(), target, &inventory],
        !super::unresolved(owner),
    )?;
    for (depth, &ordinal) in ordinals.iter().enumerate() {
        crate::catalog_query_session::checkpoint(cancel)?;
        let (port, name) = position_port(capture, siblings, ordinal)?;
        route = uses.origin_with_origins([&route, &name], true)?;
        if depth + 1 == ordinals.len() {
            if !std::ptr::eq(port, entry.port()) {
                return Err(ExportAccountingError::ConflictingSourceDatum.into());
            }
            return Ok(uses.value_with_origins(SourceValue::Present(position), &[&route])?);
        }
        siblings = match port.attachment() {
            Attachment::Entity(child) => {
                let index = child
                    .record_index()
                    .ok_or(ExportAccountingError::UnobservedFailure)?;
                let (ancestor, _) =
                    capture.attachment_identity(child.guid(), index, child.attachment_target())?;
                let inventory = capture.cargo_port_inventory(index)?;
                route = uses.origin_with_origins(
                    [&route, ancestor.target_record_index().origin(), &inventory],
                    !super::unresolved(child),
                )?;
                child.ports()
            }
            Attachment::Empty => port.nested(),
            Attachment::Unresolved(_) => {
                return Err(ExportAccountingError::ConflictingSourceDatum.into());
            }
        };
    }
    Err(ExportAccountingError::ConflictingSourceDatum.into())
}
