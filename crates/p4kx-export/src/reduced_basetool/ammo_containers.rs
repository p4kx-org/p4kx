// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::CancelToken;
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::component::{self, Component, ComponentKey};
use super::record_targets::RecordTargets;
use crate::catalog_queries::ParsedCatalogQueries;
use crate::catalog_rows::staged::StagedCatalogTable;

pub(super) const PATH: &str = "configurations.ammoContainers";

pub(super) fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
    items: &RecordTargets,
) -> Result<StagedCatalogTable, ReducedError> {
    parsed.with_ammo_containers(cancel, |snapshot| {
        component::stage_selected(PATH, &snapshot, scratch, cancel, |row| {
            let key = ComponentKey::read(row.owner(), PATH)?;
            items.verify(PATH, key.record, key.guid.get())?;
            Ok(Counts {
                owner: row.owner().into(),
                initial_ammo_count: completeness::cell(PATH, row.initial_ammo_count())?,
                max_ammo_count: completeness::cell(PATH, row.max_ammo_count())?,
                max_restock_count: completeness::cell(PATH, row.max_restock_count())?,
            })
        })
    })?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Counts<'read> {
    #[serde(flatten)]
    owner: Component<'read>,
    initial_ammo_count: Cell<&'read i32>,
    max_ammo_count: Cell<&'read i32>,
    max_restock_count: Cell<&'read u32>,
}
