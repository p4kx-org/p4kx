// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;
use std::path::Path;

use p4kx_extraction::CancelToken;
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::record_identity::RecordIdentity;
use super::record_link::RecordLink;
use super::record_targets::RecordTargets;
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogRecordSelection, ContractSnapshot, MissionLocalityDefinition, ParsedCatalogQueries,
};
use crate::catalog_query_session;
use crate::catalog_rows::staged::{StagedCatalogRows, StagedCatalogTable};
use crate::guid_text::CatalogGuid;

#[cfg(test)]
#[path = "mission_localities_tests.rs"]
mod tests;

pub(super) const PATH: &str = "definitions.missionLocalities";

pub(super) fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    contracts: &ContractSnapshot<'_>,
    objects: &RecordTargets,
    scratch: &Path,
    cancel: Option<&CancelToken>,
) -> Result<StagedCatalogTable, ReducedError> {
    let mut required = HashMap::<CatalogGuid, usize>::new();
    for contract in &contracts.rows {
        catalog_query_session::checkpoint(cancel)?;
        let localities = &contract.base.offered_at.locality_guids;
        required
            .try_reserve(localities.len())
            .map_err(CatalogError::SourceUseAllocation)?;
        for &guid in localities {
            required.insert(guid, 0);
        }
    }
    let dependencies = &contracts.coverage.dependencies.forward_records;
    parsed.with_mission_localities(CatalogRecordSelection::All, cancel, |snapshot| {
        completeness::inventory(PATH, snapshot.availability, &snapshot.coverage)?;
        let mut rows = StagedCatalogRows::new(scratch, cancel);
        for source in &snapshot.rows {
            catalog_query_session::checkpoint(cancel)?;
            let header = source.header();
            let guid = header
                .guid
                .value()
                .ok_or(ReducedError::IncompleteScope(PATH))?;
            let Some(count) = required.get_mut(guid) else {
                continue;
            };
            // Only the physical prerequisite target qualifies when Records share a GUID.
            let index = header
                .record_index()
                .value()
                .ok_or(ReducedError::IncompleteScope(PATH))?;
            if dependencies.binary_search(index).is_err() {
                continue;
            }
            rows.append(&Locality::read(source, objects)?)?;
            *count += 1;
        }
        if required.values().any(|count| *count == 0) {
            return Err(ReducedError::IncompleteScope(PATH));
        }
        let table = rows.finish(snapshot.availability)?;
        completeness::rows(PATH, required.values().sum(), table.len())?;
        Ok(table)
    })?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Locality<'source> {
    #[serde(flatten)]
    identity: RecordIdentity<'source>,
    record_name: Cell<&'source str>,
    available_locations: Cell<Vec<Cell<RecordLink<'source>>>>,
}

impl<'source> Locality<'source> {
    fn read(
        source: &'source MissionLocalityDefinition<'_>,
        objects: &RecordTargets,
    ) -> Result<Self, ReducedError> {
        let header = source.header();
        completeness::value(PATH, &header.guid)?;
        completeness::value(PATH, header.record_index())?;
        completeness::value(PATH, header.class_name())?;
        completeness::value(PATH, header.record_path())?;
        Ok(Self {
            identity: header.into(),
            record_name: completeness::cell(PATH, header.record_name())?.map(|name| *name),
            available_locations: completeness::list(PATH, source.available_locations(), |link| {
                RecordLink::read_source(PATH, link, objects, |_| true)
            })?,
        })
    }
}
