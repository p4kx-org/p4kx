// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{HashMap, HashSet};

use p4kx_extraction::{FieldOrigin, ProvenanceMode, SourceUses, SourceValue, SourcedValue};

use crate::contract_loadout::{EntityKind, Loadout, LoadoutPort};
use crate::guid_text::CatalogGuid;
use crate::{CatalogError, ExportAccountingError};

#[path = "default_mount_counts.rs"]
mod counts;
#[path = "default_mount_values.rs"]
mod values;

pub use counts::{MountCounts, MountEditability, MountFlags};
use values::ItemMounts;
pub use values::{
    DefaultMountCoverage, DefaultMountEditability, MountOccurrence, VehicleMountCounts,
};

#[derive(Clone, Copy, Debug, Default)]
enum Detail {
    #[default]
    Full,
    Markers,
    Counts,
    Values,
}

/// Aggregates resolved, physical default placements while each vehicle Loadout is available.
#[derive(Default)]
pub(crate) struct DefaultMountIndex {
    items: HashMap<u32, ItemMounts>,
    owners: HashSet<u32>,
    coverage: DefaultMountCoverage,
    detail: Detail,
}

impl DefaultMountIndex {
    pub(crate) fn for_provenance(mode: ProvenanceMode) -> Self {
        let detail = match mode {
            ProvenanceMode::MarkersOnly => Detail::Markers,
            _ => Detail::Full,
        };
        Self {
            detail,
            ..Self::default()
        }
    }

    pub(crate) fn values() -> Self {
        Self {
            detail: Detail::Values,
            ..Self::default()
        }
    }

    pub(crate) fn reduced() -> Self {
        Self {
            detail: Detail::Counts,
            ..Self::default()
        }
    }

    pub(crate) const fn coverage(&self) -> &DefaultMountCoverage {
        &self.coverage
    }

    /// Observes one physical vehicle once, including resolved siblings in partial Loadouts.
    pub(crate) fn observe(&mut self, row: &Loadout) -> Result<(), CatalogError> {
        self.observe_selected(row, |_, _| true)
    }

    /// Retains selected targets while observing all roots and ancestor selectors.
    pub(crate) fn observe_selected(
        &mut self,
        row: &Loadout,
        retain: impl Fn(u32, CatalogGuid) -> bool + Copy,
    ) -> Result<(), CatalogError> {
        if row.entity_kind() != EntityKind::Ship {
            return Ok(());
        }
        let record = row.record_index();
        if row.source_record_index().value() != Some(&record) || !self.owners.insert(record) {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        self.coverage.vehicle_records += 1;
        self.coverage.vehicles_with_issues += usize::from(!row.issues().is_empty());
        self.coverage.vehicles_with_missing_implementation +=
            usize::from(row.missing_vehicle_implementation);
        let identity = (!matches!(self.detail, Detail::Values))
            .then(|| (row.source_entity_guid(), row.source_entity_kind()));
        let mut path = MountPath {
            record,
            guid: CatalogGuid(row.entity_guid()),
            ordinals: Vec::new(),
            owner_origins: identity.as_ref().map(|(guid, kind)| {
                [
                    row.source_record_index().origin(),
                    guid.origin(),
                    kind.origin(),
                ]
            }),
            selectors: Vec::new(),
        };
        self.ports(row.ports(), &mut path, retain)
    }

    fn ports<'row>(
        &mut self,
        ports: &'row [LoadoutPort],
        path: &mut MountPath<'row>,
        retain: impl Fn(u32, CatalogGuid) -> bool + Copy,
    ) -> Result<(), CatalogError> {
        for (ordinal, port) in ports.iter().enumerate() {
            if port.unresolved().is_some() {
                self.coverage.unresolved_ports += 1;
                continue;
            }
            if port.docked_vehicle() {
                continue;
            }
            let target = port.source_constraints().attachment();
            if target.is_none() && (port.item_guid().is_some() || port.item_class_name().is_some())
            {
                self.coverage.unbound_attachments += 1;
                continue;
            }
            if target.is_none() && port.ports().is_empty() {
                continue;
            }
            let checkpoint = path.selectors.len();
            path.ordinals.push(ordinal);
            if path.owner_origins.is_some() {
                path.selectors.push(port.name().origin());
            }
            if let Some(target) = target {
                self.attachment(target, port, path, retain)?;
            }
            self.ports(port.ports(), path, retain)?;
            path.selectors.truncate(checkpoint);
            path.ordinals.pop();
        }
        Ok(())
    }

    fn attachment<'row>(
        &mut self,
        target: &'row crate::loadout::alignment::AttachmentIdentity,
        port: &LoadoutPort,
        path: &mut MountPath<'row>,
        retain: impl Fn(u32, CatalogGuid) -> bool + Copy,
    ) -> Result<(), CatalogError> {
        let (Some(record), Some(guid)) = (
            target.target_record_index().value(),
            target.target_guid().value(),
        ) else {
            return Err(ExportAccountingError::MissingFieldInspection.into());
        };
        if port.item_guid() != Some(guid.get()) {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        if path.owner_origins.is_some() {
            path.selectors.extend([
                target.target_record_index().origin(),
                target.target_guid().origin(),
            ]);
        }
        if !retain(*record, *guid) {
            return Ok(());
        }
        let item = self
            .items
            .entry(*record)
            .or_insert_with(|| ItemMounts::new(*guid, self.detail));
        if item.guid != *guid {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        let first_on_vehicle = item.observe(
            path.record,
            path.guid,
            &path.ordinals,
            port.source_flags(),
            port.raw_flags.as_deref(),
        )?;
        let Some(owner_origins) = path.owner_origins else {
            return Ok(());
        };
        if first_on_vehicle {
            for origin in owner_origins {
                item.add_origin(origin);
            }
        }
        for origin in &path.selectors {
            item.add_origin(origin);
        }
        item.add_origin(port.source_flags().origin());
        if let Some(raw) = &port.raw_flags {
            item.add_origin(raw.origin());
        }
        Ok(())
    }

    fn take(&mut self, record: u32, guid: CatalogGuid) -> Result<ItemMounts, CatalogError> {
        let item = self
            .items
            .remove(&record)
            .unwrap_or_else(|| ItemMounts::new(guid, self.detail));
        if item.guid != guid {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        }
        Ok(item)
    }

    pub(crate) fn take_values(
        &mut self,
        record: u32,
        guid: CatalogGuid,
    ) -> Result<DefaultMountEditability, CatalogError> {
        self.take(record, guid).map(ItemMounts::finish)
    }

    /// Materializes all original contributors for an admitted Item in the canonical catalog.
    pub(crate) fn take_full(
        &mut self,
        record: u32,
        guid: CatalogGuid,
        sources: &SourceUses,
        item_origin: &FieldOrigin,
    ) -> Result<SourcedValue<DefaultMountEditability>, CatalogError> {
        let mut item = self.take(record, guid)?;
        let origins = std::mem::take(&mut item.origins);
        let contributing: Vec<_> = std::iter::once(item_origin).chain(&origins).collect();
        Ok(sources.value_with_origins(SourceValue::Present(item.finish()), &contributing)?)
    }

    /// Materializes counts and their encryption marker across independent owner visits.
    pub(crate) fn take_reduced(
        &mut self,
        record: u32,
        guid: CatalogGuid,
    ) -> Result<(DefaultMountEditability, Option<bool>), CatalogError> {
        let item = self.take(record, guid)?;
        let encrypted = item.encrypted;
        Ok((item.finish(), encrypted))
    }
}

struct MountPath<'row> {
    record: u32,
    guid: CatalogGuid,
    ordinals: Vec<usize>,
    owner_origins: Option<[&'row FieldOrigin; 3]>,
    selectors: Vec<&'row FieldOrigin>,
}

#[cfg(test)]
#[path = "default_mount_editability_tests.rs"]
mod tests;
