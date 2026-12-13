// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::ENTITY_TYPE;
use p4kx_export::CatalogSummary;
use p4kx_extraction::{Archive, DataForge, DataForgeEntry};
use serde::Serialize;
use serde_json::Value;

use super::TestResult;
use crate::authored_component_witness::{compare_marker_row, read_scoped_full_catalog};
use crate::real_archive_catalog_table_parity::Origins;

pub(crate) struct WeaponSourceCatalog {
    pub(crate) document: Value,
    pub(crate) summary: CatalogSummary,
}

impl WeaponSourceCatalog {
    pub(crate) fn read(
        archive: &Archive,
        entry: &DataForgeEntry,
        forge: &DataForge<'_>,
        owner: u32,
    ) -> TestResult<Self> {
        let (document, summary) =
            read_scoped_full_catalog(archive, entry, forge, owner, ENTITY_TYPE)?;
        Ok(Self { document, summary })
    }

    pub(crate) fn row(
        &self,
        dataset: &str,
        index_field: &str,
        record: u32,
        actual: &impl Serialize,
    ) -> TestResult<&Value> {
        self.selected_row(dataset, actual, |row| {
            row.pointer(index_field).and_then(Value::as_u64) == Some(u64::from(record))
        })
        .map_err(|error| format!("physical Record {record}: {error}").into())
    }

    pub(crate) fn selected_row(
        &self,
        dataset: &str,
        actual: &impl Serialize,
        matches_slot: impl Fn(&Value) -> bool,
    ) -> TestResult<&Value> {
        let rows = self
            .document
            .pointer(dataset)
            .and_then(Value::as_array)
            .ok_or_else(|| format!("missing weapon producer dataset {dataset}"))?;
        let mut matches = rows.iter().filter(|row| matches_slot(row));
        let (Some(row), None) = (matches.next(), matches.next()) else {
            return Err(format!("expected one physical Full producer row at {dataset}").into());
        };
        let mut origins = Origins::default();
        origins.extend(self.summary.source_inventory(), std::slice::from_ref(row))?;
        origins.verify_in_document(&self.document)?;
        compare_marker_row(row, actual).map_err(|error| format!("{dataset}: {error}"))?;
        Ok(row)
    }
}
