// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogPublicationMode;
use p4kx_extraction::{Archive, DataForgeEntry, SourceLocation};
use serde_json::Value;

use super::{Layout, database};
use crate::catalog_item_stats::inventory_entities as entities;
use crate::commodity_v3_fixture::{self as common, TestResult};
use crate::health_origin_assertions as proof;
use crate::sdk_fixture_catalogs::FixtureCatalogs;

#[path = "equipment_attachment_walk.rs"]
mod attachment_walk;
#[path = "equipment_attachment_fixture.rs"]
mod attachments;
#[path = "equipment_bounds_fixture.rs"]
mod bounds;
#[path = "equipment_bounds_walk.rs"]
mod bounds_walk;
#[path = "equipment_configuration_failures.rs"]
mod failures;
#[path = "equipment_configuration_parity.rs"]
mod parity;
#[path = "equipment_configuration_selection.rs"]
mod selection;
#[path = "equipment_units_walk.rs"]
mod units;
#[path = "equipment_configuration_visit.rs"]
mod visit;

const ATTACHMENTS: &str = "/configurations/itemAttachmentConstraints";
const BOUNDS: &str = "/configurations/itemBounds";

fn catalog(archive: &Archive, mode: CatalogPublicationMode) -> TestResult<Value> {
    let mut options = common::options();
    options.publication_mode = mode;
    let catalogs = FixtureCatalogs::build(archive, &DataForgeEntry::read(archive)?, options)?;
    for table in [ATTACHMENTS, BOUNDS] {
        let path = format!("{table}/rows");
        for (ordinal, row) in proof::rows(&catalogs.markers, &path)?.iter().enumerate() {
            let index = row
                .pointer("/ownerRecordIndex/value")
                .and_then(Value::as_u64)
                .ok_or("physical configuration Record")?;
            catalogs.assert_row_sources(&format!("{path}/{ordinal}"))?;
            let contributors = catalogs.contributors(&format!("{path}/{ordinal}/ownerGuid"))?;
            let [header] = contributors.as_slice() else {
                return Err("one original owner GUID header".into());
            };
            assert!(
                matches!(header.location(), SourceLocation::Subresource {namespace, indices, field}
                if namespace == "dataforgeRecordHeader" && indices.as_slice() == [index] && field == "guid"),
                "the {table} original GUID belongs to physical Record {index}"
            );
        }
    }
    Ok(catalogs.markers)
}

fn selected_rows<'a>(
    catalog: &'a Value,
    table: &str,
    physical: Option<&[u32]>,
) -> TestResult<Vec<&'a Value>> {
    let rows = proof::rows(catalog, &format!("{table}/rows"))?;
    Ok(rows
        .iter()
        .filter(|row| {
            physical.is_none_or(|selected| {
                row.pointer("/ownerRecordIndex/value")
                    .and_then(Value::as_u64)
                    .is_some_and(|index| {
                        selected
                            .iter()
                            .any(|selected| u64::from(*selected) == index)
                    })
            })
        })
        .collect())
}
