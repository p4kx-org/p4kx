// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::Arc;

use p4kx_extraction::CancelToken;
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use crate::HealthText;
use crate::catalog_queries::starmap::{ContainerInstanceKey, JumpEndpoint, JumpInventorySnapshot};
use crate::catalog_read::loose_archive_path;
use crate::catalog_rows::staged::{StagedCatalogRows, StagedCatalogTable};
use crate::catalog_table::DatasetAvailability;
use crate::guid_text::CatalogGuid;
use crate::starmap_containers::jump_gate::JumpGate;
use crate::starmap_containers::jump_operating::{OperatingConfiguration, OperatingEntity};

pub(super) const ENDPOINTS: &str = "placements.jumpEndpoints";
pub(super) const CONNECTIONS: &str = "projections.jumpConnections";

pub(super) struct JumpInventory {
    pub(super) endpoints: StagedCatalogTable,
    pub(super) connections: StagedCatalogTable,
    pub(super) diagnostic: Option<JumpScopeDiagnostic>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct JumpScopeDiagnostic {
    kind: JumpScopeIssue,
    occurrences: NonZeroUsize,
    #[serde(skip_serializing_if = "Option::is_none")]
    missing_container_paths: Option<Arc<[HealthText]>>,
}

impl JumpScopeDiagnostic {
    fn verified_missing(mut paths: Vec<HealthText>) -> Option<Self> {
        let occurrences = NonZeroUsize::new(paths.len())?;
        let missing_container_paths = paths
            .iter()
            .all(|path| loose_archive_path::valid(path))
            .then(|| {
                paths.sort_unstable();
                Arc::from(paths)
            });
        Some(Self {
            kind: JumpScopeIssue::VerifiedMissingContainerTargets,
            occurrences,
            missing_container_paths,
        })
    }
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
enum JumpScopeIssue {
    VerifiedMissingContainerTargets,
}

pub(super) fn stage(
    source: &JumpInventorySnapshot,
    verified_missing_targets: Option<Vec<HealthText>>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
) -> Result<JumpInventory, ReducedError> {
    let endpoint_availability = source.endpoint_availability;
    let connection_availability = source.connections.availability();
    let diagnostic = verified_missing_targets
        .filter(|_| {
            matches!(endpoint_availability, DatasetAvailability::Unavailable)
                && matches!(connection_availability, DatasetAvailability::Unavailable)
        })
        .and_then(JumpScopeDiagnostic::verified_missing);
    if diagnostic.is_none() {
        require_available_scope(ENDPOINTS, endpoint_availability)?;
        require_available_scope(CONNECTIONS, connection_availability)?;
    }
    let endpoints = &source.endpoints;
    let mut rows = StagedCatalogRows::new(scratch, cancel);
    for endpoint in endpoints {
        rows.append(&Endpoint::read(endpoint)?)?;
    }
    let staged = rows.finish(endpoint_availability)?;
    completeness::rows(ENDPOINTS, endpoints.len(), staged.len())?;
    let connections = StagedCatalogRows::new(scratch, cancel).finish(connection_availability)?;
    completeness::rows(
        CONNECTIONS,
        source.connections.rows().len(),
        connections.len(),
    )?;
    Ok(JumpInventory {
        endpoints: staged,
        connections,
        diagnostic,
    })
}

const fn require_available_scope(
    path: &'static str,
    availability: DatasetAvailability,
) -> Result<(), ReducedError> {
    if matches!(availability, DatasetAvailability::Unavailable) {
        return Err(ReducedError::IncompleteScope(path));
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Endpoint<'read> {
    instance_id: Cell<&'read ContainerInstanceKey>,
    system: Cell<&'read str>,
    starmap_record_guid: Cell<&'read CatalogGuid>,
    starmap_record_index: Cell<&'read u32>,
    starmap_type: Cell<&'read str>,
    world_position: Cell<&'read [f64; 3]>,
    target_path: Cell<&'read str>,
    target_candidates: Cell<Vec<Cell<Entry>>>,
    gate: Cell<Gate<'read>>,
    declared_partner: Cell<&'read CatalogGuid>,
}

impl<'read> Endpoint<'read> {
    fn read(value: &'read JumpEndpoint) -> Result<Self, ReducedError> {
        Ok(Self {
            instance_id: completeness::cell(ENDPOINTS, value.instance_id())?,
            system: completeness::cell(ENDPOINTS, value.system())?.map(String::as_str),
            starmap_record_guid: completeness::cell(ENDPOINTS, value.starmap_record_guid())?,
            starmap_record_index: completeness::cell(ENDPOINTS, value.starmap_record_index())?,
            starmap_type: completeness::cell(ENDPOINTS, value.starmap_type())?.map(|name| *name),
            world_position: completeness::cell(ENDPOINTS, value.world_position())?,
            target_path: completeness::cell(ENDPOINTS, value.target_path())?.map(String::as_str),
            target_candidates: completeness::list(ENDPOINTS, value.target_candidates(), |entry| {
                Ok(Entry {
                    entry_index: entry.entry_index(),
                })
            })?,
            gate: completeness::cell(ENDPOINTS, value.gate())?.try_map(Gate::read)?,
            declared_partner: completeness::cell(ENDPOINTS, value.declared_partner())?,
        })
    }
}

#[derive(Serialize)]
struct Gate<'read> {
    marker: Cell<&'read bool>,
    entities: Vec<GateEntity<'read>>,
}

impl<'read> Gate<'read> {
    fn read(value: &'read JumpGate) -> Result<Self, ReducedError> {
        let mut entities = Vec::with_capacity(value.entities().len());
        for entity in value.entities() {
            entities.push(GateEntity {
                cry_guid: completeness::cell(ENDPOINTS, &entity.cry_guid)?,
                operating_entity: completeness::cell(ENDPOINTS, &entity.operating_entity)?,
                operating_configurations: completeness::cell(
                    ENDPOINTS,
                    &entity.operating_configurations,
                )?
                .map(Vec::as_slice),
            });
        }
        Ok(Self {
            marker: completeness::cell(ENDPOINTS, value.marker())?,
            entities,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GateEntity<'read> {
    cry_guid: Cell<&'read CatalogGuid>,
    operating_entity: Cell<&'read OperatingEntity>,
    operating_configurations: Cell<&'read [OperatingConfiguration]>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    entry_index: u32,
}
