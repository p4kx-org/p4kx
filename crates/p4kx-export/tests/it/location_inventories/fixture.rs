// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::borrow::Borrow;

use p4kx_export::catalog_queries::CatalogRecordSelection;
use p4kx_export::catalog_queries::starmap::{LocationInventory, with_location_inventories};
use p4kx_testkit::DataForgeBuilder;

use crate::commodity_v3_fixture::{DcbOrigin, TestResult, open};

#[path = "database.rs"]
mod data;
pub(crate) use data::database;
pub(super) use data::{FAMILY, OWNER, owner};

pub(crate) fn with_owner<T>(
    database: impl Borrow<DataForgeBuilder>,
    inspect: impl FnOnce(&LocationInventory<'_>) -> T,
) -> TestResult<T> {
    let (_folder, archive) = open(database.borrow(), DcbOrigin::Plain)?;
    with_location_inventories(&archive, CatalogRecordSelection::All, None, |snapshot| {
        let [owner] = snapshot.rows() else {
            return Err("expected one inventory owner".into());
        };
        Ok(inspect(owner))
    })?
}
