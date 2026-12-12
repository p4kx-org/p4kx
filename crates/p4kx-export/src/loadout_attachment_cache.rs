// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::sync::Mutex;

use p4kx_assembly::PortDefinitionPosition;

use super::coordinates::{self, OwnerCoordinateCache, ReachedOwners};
use super::{AlignmentDependency, AlignmentDependencyState, AlignmentRole, DirectAlignment};
use crate::catalog_query_session;
use crate::catalog_v3::catalog_item_alignment::{
    AttachmentDefinitionLink, ComponentOwnerCoordinate, PortDefinitionLink, PortOwnerCoordinate,
};
use crate::loadout::alignment::AlignmentLookup;
use crate::{CatalogError, ExportAccountingError};

/// Lends one coordinate cache per active resolution without holding the lock during reads.
pub(crate) struct AlignmentCaches {
    ports: bool,
    idle: Mutex<Vec<AlignmentOwnerCache>>,
}

impl AlignmentCaches {
    pub(crate) const fn new(ports: bool) -> Self {
        Self {
            ports,
            idle: Mutex::new(Vec::new()),
        }
    }

    pub(crate) fn with_cache<T>(
        &self,
        read: impl FnOnce(&mut AlignmentOwnerCache) -> Result<T, CatalogError>,
    ) -> Result<T, CatalogError> {
        let idle = crate::export_evidence_lock::lock(&self.idle)?.pop();
        let mut cache = idle.unwrap_or_else(|| {
            let cache = AlignmentOwnerCache::new();
            if self.ports {
                cache.with_ports()
            } else {
                cache
            }
        });
        let result = read(&mut cache)?;
        crate::export_evidence_lock::lock(&self.idle)?.push(cache);
        Ok(result)
    }
}

/// Retains complete physical coordinates for one Marker Loadout visit.
pub(crate) struct AlignmentOwnerCache {
    attachments: OwnerCoordinateCache<ComponentOwnerCoordinate>,
    ports: Option<OwnerCoordinateCache<PortOwnerCoordinate>>,
}

impl AlignmentOwnerCache {
    pub(crate) const fn new() -> Self {
        Self {
            attachments: OwnerCoordinateCache::new(),
            ports: None,
        }
    }

    pub(crate) fn with_ports(mut self) -> Self {
        self.ports = Some(OwnerCoordinateCache::new());
        self
    }
}

/// Resolves links while recording each owner's independently reached roles.
pub(crate) struct CachedAlignment<'owner, 'source> {
    direct: &'owner mut DirectAlignment<'source>,
    cache: &'owner mut AlignmentOwnerCache,
    attachments: BTreeMap<u32, ReachedOwners<ComponentOwnerCoordinate>>,
    ports: BTreeMap<u32, ReachedOwners<PortOwnerCoordinate>>,
    fleet: Option<BTreeMap<(u32, AlignmentRole), AlignmentDependencyState>>,
}

impl<'owner, 'source> CachedAlignment<'owner, 'source> {
    pub(crate) const fn new(
        direct: &'owner mut DirectAlignment<'source>,
        cache: &'owner mut AlignmentOwnerCache,
    ) -> Self {
        Self {
            direct,
            cache,
            attachments: BTreeMap::new(),
            ports: BTreeMap::new(),
            fleet: None,
        }
    }

    pub(crate) fn for_fleet(
        direct: &'owner mut DirectAlignment<'source>,
        cache: &'owner mut AlignmentOwnerCache,
    ) -> Self {
        debug_assert!(
            cache.ports.is_some(),
            "fleet alignment projects port coordinates instead of retaining direct rows"
        );
        Self {
            fleet: Some(BTreeMap::new()),
            ..Self::new(direct, cache)
        }
    }

    pub(crate) fn dependencies(&self) -> Vec<AlignmentDependency> {
        if let Some(fleet) = &self.fleet {
            return fleet
                .iter()
                .map(|(&(record_index, role), &state)| AlignmentDependency {
                    record_index,
                    role,
                    state,
                })
                .collect();
        }
        let mut dependencies: Vec<AlignmentDependency> = self
            .direct
            .dependencies()
            .chain(coordinates::dependencies(
                &self.attachments,
                AlignmentRole::Attachment,
            ))
            .chain(coordinates::dependencies(&self.ports, AlignmentRole::Port))
            .collect();
        dependencies.sort_unstable_by_key(|dependency| (dependency.record_index, dependency.role));
        dependencies
    }
}

impl AlignmentLookup for CachedAlignment<'_, '_> {
    fn finish_owner(&mut self) -> Result<(), CatalogError> {
        let Some(fleet) = &mut self.fleet else {
            return Ok(());
        };
        for dependency in coordinates::dependencies(&self.attachments, AlignmentRole::Attachment)
            .chain(coordinates::dependencies(&self.ports, AlignmentRole::Port))
        {
            let key = (dependency.record_index, dependency.role);
            if let Some(previous) = fleet.insert(key, dependency.state)
                && previous != dependency.state
            {
                return Err(ExportAccountingError::ConflictingSourceDatum.into());
            }
        }
        self.attachments.clear();
        self.ports.clear();
        Ok(())
    }

    fn port(
        &mut self,
        position: PortDefinitionPosition,
    ) -> Result<PortDefinitionLink, CatalogError> {
        let Some(cache) = &mut self.cache.ports else {
            return self.direct.port(position);
        };
        catalog_query_session::checkpoint(self.direct.reader.cancel)?;
        let record = position.record_index();
        let owners = cache.reach(&mut self.ports, record, || {
            self.direct.reader.read_port_owners(record)
        })?;
        let Some(owners) = owners else {
            return Ok(PortDefinitionLink::NotProjected);
        };
        let component = u32::try_from(position.component_ordinal())
            .map_err(|_| ExportAccountingError::CounterOverflow)?;
        let port = u32::try_from(position.port_ordinal())
            .map_err(|_| ExportAccountingError::CounterOverflow)?;
        let Ok(index) = owners.binary_search_by_key(&(component, port), PortOwnerCoordinate::key)
        else {
            return Ok(PortDefinitionLink::NotProjected);
        };
        let coordinate = *owners
            .get(index)
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        self.direct.reader.bind_port_owner(record, coordinate)
    }

    fn attachment(
        &mut self,
        record: u32,
        component: Option<usize>,
    ) -> Result<AttachmentDefinitionLink, CatalogError> {
        let Some(component) = component else {
            return Ok(AttachmentDefinitionLink::NotDeclared);
        };
        catalog_query_session::checkpoint(self.direct.reader.cancel)?;
        let Some(owners) = self
            .cache
            .attachments
            .reach(&mut self.attachments, record, || {
                self.direct.reader.read_attachment_owners(record)
            })?
        else {
            return Ok(AttachmentDefinitionLink::NotProjected);
        };
        let ordinal =
            u32::try_from(component).map_err(|_| ExportAccountingError::CounterOverflow)?;
        let Ok(index) = owners.binary_search_by_key(&ordinal, ComponentOwnerCoordinate::ordinal)
        else {
            return Ok(AttachmentDefinitionLink::NotProjected);
        };
        let coordinate = *owners
            .get(index)
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        self.direct.reader.bind_attachment_owner(record, coordinate)
    }
}
