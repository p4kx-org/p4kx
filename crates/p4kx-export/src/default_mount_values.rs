// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::{FieldOrigin, SourcedValue};
use schemars::JsonSchema;
use serde::Serialize;

use super::Detail;
use super::counts::{Classification, MountCounts};
use crate::catalog_v3::resource_network_placements::LoadoutPosition;
use crate::guid_text::CatalogGuid;
use crate::{CatalogError, ExportAccountingError};

/// Original default vehicle mount occurrences for one physical Item.
#[derive(Debug, Default, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct DefaultMountEditability {
    /// Combined counts for all vehicle Records.
    #[serde(flatten)]
    pub counts: MountCounts,
    /// Number of distinct physical vehicle Records contributing mounts.
    pub vehicle_record_count: usize,
    /// Per-vehicle counts in ascending physical Record order.
    pub by_vehicle: Vec<VehicleMountCounts>,
    /// Individual occurrences in the canonical catalog.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mounts: Option<Vec<MountOccurrence>>,
}

/// Mount counts under one physical vehicle default Loadout.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct VehicleMountCounts {
    /// Original vehicle Record position.
    pub vehicle_record_index: u32,
    /// Original vehicle Record GUID.
    pub vehicle_guid: CatalogGuid,
    /// Counts for this vehicle's own and nested default placements.
    #[serde(flatten)]
    pub counts: MountCounts,
}

/// One selected mount and the effective original flag field at that occurrence.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct MountOccurrence {
    /// The physical owner and the ordinal path through its default Loadout.
    pub position: LoadoutPosition,
    /// Effective flags from the selected Record port or vehicle definition.
    pub flags: SourcedValue<Vec<String>>,
    /// Original effective DataForge field or vehicle XML attribute before flag tokenization.
    pub raw_flags: SourcedValue<String>,
}

/// Build-wide scope of the observed vehicle default Loadouts.
#[derive(Debug, Default, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct DefaultMountCoverage {
    /// Physical vehicle Loadout rows examined.
    pub vehicle_records: usize,
    /// Examined vehicle rows with any resolver diagnosis.
    pub vehicles_with_issues: usize,
    /// Vehicle rows whose resolver encountered a missing root implementation file.
    pub vehicles_with_missing_implementation: usize,
    /// Port occurrences skipped because their selected attachment was unresolved.
    pub unresolved_ports: usize,
    /// Selected attachments without an available physical target Record.
    pub unbound_attachments: usize,
}

pub(super) struct ItemMounts {
    pub(super) guid: CatalogGuid,
    detail: Detail,
    counts: MountCounts,
    vehicles: BTreeMap<u32, VehicleMountCounts>,
    occurrences: Option<Vec<MountOccurrence>>,
    pub(super) origins: Vec<FieldOrigin>,
    pub(super) encrypted: Option<bool>,
}

impl ItemMounts {
    pub(super) fn new(guid: CatalogGuid, detail: Detail) -> Self {
        Self {
            guid,
            detail,
            counts: MountCounts::default(),
            vehicles: BTreeMap::new(),
            occurrences: (!matches!(detail, Detail::Counts)).then(Vec::new),
            origins: Vec::new(),
            encrypted: Some(false),
        }
    }

    pub(super) fn observe(
        &mut self,
        owner: u32,
        owner_guid: CatalogGuid,
        path: &[usize],
        flags: &SourcedValue<Vec<String>>,
        raw_flags: Option<&SourcedValue<String>>,
    ) -> Result<bool, CatalogError> {
        let previous_owners = self.vehicles.len();
        let vehicle = self
            .vehicles
            .entry(owner)
            .or_insert_with(|| VehicleMountCounts {
                vehicle_record_index: owner,
                vehicle_guid: owner_guid,
                counts: MountCounts::default(),
            });
        if vehicle.vehicle_guid != owner_guid {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let mount = Classification::from_flags(flags);
        self.counts.observe(mount);
        vehicle.counts.observe(mount);
        if let Some(occurrences) = &mut self.occurrences {
            occurrences.push(MountOccurrence {
                position: LoadoutPosition::from_port_ordinals(owner, path)?,
                flags: flags.clone(),
                raw_flags: raw_flags
                    .ok_or(ExportAccountingError::MissingFieldInspection)?
                    .clone(),
            });
        }
        Ok(self.vehicles.len() != previous_owners)
    }

    pub(super) fn add_origin(&mut self, origin: &FieldOrigin) {
        self.encrypted = match (self.encrypted, origin.contains_encrypted_source()) {
            (Some(true), _) | (_, Some(true)) => Some(true),
            (Some(false), Some(false)) => Some(false),
            _ => None,
        };
        let retain = match self.detail {
            Detail::Full => true,
            Detail::Markers => !self.origins.iter().any(|known| {
                known.contains_encrypted_source() == origin.contains_encrypted_source()
                    && known.source_set_complete() == origin.source_set_complete()
            }),
            Detail::Counts => false,
        };
        if retain {
            self.origins.push(origin.clone());
        }
    }

    pub(super) fn finish(self) -> DefaultMountEditability {
        DefaultMountEditability {
            counts: self.counts,
            vehicle_record_count: self.vehicles.len(),
            by_vehicle: self.vehicles.into_values().collect(),
            mounts: self.occurrences,
        }
    }
}
