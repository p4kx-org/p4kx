// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::CancelToken;
use serde::Serialize;

use super::ReducedError;
use super::cell::Cell;
use super::completeness;
use super::component::{self, Component, ComponentKey};
use crate::catalog_queries::equipment::durability::TurretHealth;
use crate::catalog_queries::{CatalogRecordSelection, ParsedCatalogQueries};
use crate::catalog_rows::staged::StagedCatalogTable;

pub(super) const PATH: &str = "configurations.turretHealth";

pub(super) fn collect(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    cancel: Option<&CancelToken>,
) -> Result<StagedCatalogTable, ReducedError> {
    parsed.with_turret_health(CatalogRecordSelection::All, cancel, |snapshot| {
        component::stage_selected(PATH, &snapshot, scratch, cancel, Access::read)
    })?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Access<'read> {
    #[serde(flatten)]
    owner: Component<'read>,
    allow_vehicle_pilot: Cell<&'read bool>,
}

impl<'read> Access<'read> {
    fn read(original: &'read TurretHealth<'_>) -> Result<Self, ReducedError> {
        ComponentKey::read(original.owner(), PATH)?;
        Ok(Self {
            owner: original.owner().into(),
            allow_vehicle_pilot: completeness::cell(PATH, original.allow_vehicle_pilot())?,
        })
    }
}
