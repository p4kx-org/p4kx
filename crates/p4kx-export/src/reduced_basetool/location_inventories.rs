// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::{CancelToken, SourcedValue};
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::record_identity::RecordIdentity;
use super::record_link::RecordLink;
use super::record_targets::RecordTargets;
use crate::Kind;
use crate::catalog_queries::starmap::LocationInventory;
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use crate::catalog_query_session;
use crate::catalog_record_reference::CatalogRecordReference;
use crate::catalog_rows::staged::{StagedCatalogRows, StagedCatalogTable};

#[cfg(test)]
#[path = "location_inventories_tests.rs"]
mod tests;

pub(super) const PATH: &str = "placements.locationInventories";

pub(super) fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    objects: &RecordTargets,
    scratch: &Path,
    cancel: Option<&CancelToken>,
) -> Result<StagedCatalogTable, ReducedError> {
    parsed.with_location_inventories(CatalogRecordSelection::All, cancel, |snapshot| {
        let availability = snapshot.availability();
        completeness::inventory(PATH, availability, snapshot.coverage())?;
        let mut rows = StagedCatalogRows::new(scratch, cancel);
        for source in snapshot.rows() {
            catalog_query_session::checkpoint(cancel)?;
            rows.append(&Inventory::read(source, objects)?)?;
        }
        let table = rows.finish(availability)?;
        completeness::rows(PATH, snapshot.rows().len(), table.len())?;
        Ok(table)
    })?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Inventory<'a> {
    #[serde(flatten)]
    identity: RecordIdentity<'a>,
    locations: Cell<Vec<Cell<Registration<'a>>>>,
    location_redirects: Cell<Vec<Cell<Redirect<'a>>>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Registration<'a> {
    location: Cell<RecordLink<'a>>,
    visible_to_player: Cell<&'a bool>,
    lawful: Cell<&'a bool>,
    impound_location: Cell<&'a bool>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Redirect<'a> {
    location: Cell<RecordLink<'a>>,
    inventory_location: Cell<RecordLink<'a>>,
}

impl<'a> Inventory<'a> {
    fn read(
        source: &'a LocationInventory<'_>,
        objects: &RecordTargets,
    ) -> Result<Self, ReducedError> {
        let header = source.header();
        completeness::value(PATH, &header.guid())?;
        completeness::value(PATH, header.record_index())?;
        completeness::value(PATH, header.class_name())?;
        completeness::value(PATH, header.record_path())?;
        let link = |value: &'a SourcedValue<CatalogRecordReference>| {
            completeness::cell(PATH, value)?
                .try_map(|target| RecordLink::read(PATH, target, Kind::StarmapObjects, objects))
        };
        Ok(Self {
            identity: header.into(),
            locations: completeness::list(PATH, source.locations(), |slot| {
                Ok(Registration {
                    location: link(slot.location())?,
                    visible_to_player: completeness::cell(PATH, slot.visible_to_player())?,
                    lawful: completeness::cell(PATH, slot.lawful())?,
                    impound_location: completeness::cell(PATH, slot.impound_location())?,
                })
            })?,
            location_redirects: completeness::list(
                PATH,
                source.location_redirects(),
                |redirect| {
                    Ok(Redirect {
                        location: link(redirect.location())?,
                        inventory_location: link(redirect.inventory_location())?,
                    })
                },
            )?,
        })
    }
}
