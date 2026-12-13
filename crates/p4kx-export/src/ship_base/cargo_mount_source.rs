// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::{FieldOrigin, SourceUse, SourceUseRef, SourceUseRole, SourcedValue};
use schemars::JsonSchema;
use serde::Serialize;

use super::{CapacityEvidence, CapacitySource, GeometryOrigin};
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_v3::resource_network_placements::LoadoutPosition;
use crate::guid_text::CatalogGuid;
use crate::loadout::alignment::AttachmentIdentity;
use crate::schema_fields::every_field_required;
use crate::ship_base::cargo::cargo_geometry_origin::DimensionsOrigin;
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
