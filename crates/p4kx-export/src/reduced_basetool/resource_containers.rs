// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;
use std::path::Path;

use p4kx_extraction::{CancelToken, SourcedValue};
use serde::Serialize;

use super::ReducedError;
use super::cargo_measurements::Capacity;
use super::cell::Cell;
use super::completeness;
use super::component::{self, Component, ComponentKey};
use super::record_link::RecordLink;
use super::record_targets::RecordTargets;
use crate::catalog_queries::equipment::fuel::ResourceContainer;
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use crate::catalog_reference;
use crate::catalog_rows::staged::StagedCatalogTable;
use crate::guid_text::CatalogGuid;
use crate::source_value_catalog::SourceRecordReference;
use crate::{CatalogError, Kind};

#[cfg(test)]
#[path = "resource_containers_tests.rs"]
mod tests;

pub(super) const PATH: &str = "configurations.resourceContainers";

pub(super) fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
    resources: &RecordTargets,
    groups: &RecordTargets,
) -> Result<StagedCatalogTable, ReducedError> {
    let owners = tank_owners(parsed, cancel)?;
    parsed.with_resource_containers(CatalogRecordSelection::All, cancel, |snapshot| {
        component::stage_filtered(PATH, &snapshot, scratch, cancel, |row| {
            let key = ComponentKey::read(row.owner(), PATH)?;
            let Some(guid) = owners.get(&key.record) else {
                return Ok(None);
            };
            if *guid != key.guid {
                return Err(ReducedError::IncompleteScope(PATH));
            }
            Container::read(row, resources, groups).map(Some)
        })
    })?
}

fn tank_owners(
    parsed: &ParsedCatalogQueries<'_>,
    cancel: Option<&CancelToken>,
) -> Result<HashMap<u32, CatalogGuid>, ReducedError> {
    parsed.with_fuel_tanks(CatalogRecordSelection::All, cancel, |snapshot| {
        completeness::inventory(PATH, snapshot.availability(), snapshot.coverage())?;
        let mut owners = HashMap::new();
        owners
            .try_reserve(snapshot.rows().len())
            .map_err(CatalogError::SourceUseAllocation)?;
        for tank in snapshot.rows() {
            let key = ComponentKey::read(tank.owner(), PATH)?;
            if owners
                .insert(key.record, key.guid)
                .is_some_and(|guid| guid != key.guid)
            {
                return Err(ReducedError::IncompleteScope(PATH));
            }
        }
        Ok(owners)
    })?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Container<'read> {
    #[serde(flatten)]
    owner: Component<'read>,
    capacity: Cell<Capacity<'read>>,
    inclusive_resources: Cell<Vec<Cell<RecordLink<'read>>>>,
    inclusive_groups: Cell<Vec<Cell<RecordLink<'read>>>>,
}

impl<'read> Container<'read> {
    fn read(
        original: &'read ResourceContainer<'_>,
        resources: &RecordTargets,
        groups: &RecordTargets,
    ) -> Result<Self, ReducedError> {
        Ok(Self {
            owner: original.owner().into(),
            capacity: Capacity::cell(PATH, &original.capacity)?,
            inclusive_resources: links(
                &original.inclusive_resources,
                Kind::ResourceTypes,
                resources,
            )?,
            inclusive_groups: links(&original.inclusive_groups, Kind::ResourceGroups, groups)?,
        })
    }
}

fn links<'read>(
    source: &'read SourcedValue<Vec<SourcedValue<Box<SourceRecordReference<'_>>>>>,
    kind: Kind,
    targets: &RecordTargets,
) -> Result<Cell<Vec<Cell<RecordLink<'read>>>>, ReducedError> {
    completeness::list(PATH, source, |link| {
        RecordLink::read_source(PATH, link, targets, |source_type| {
            catalog_reference::actual_kind(source_type) == Some(kind)
        })
    })
}
