// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_assembly::ENTITY_TYPE;
use p4kx_export::catalog_queries::equipment::{ComponentOwner, EquipmentSnapshot};
use p4kx_export::{CatalogOptions, CatalogPublicationMode, CatalogSummary, build_catalog_from};
use p4kx_extraction::{Archive, Build, DataForge, DataForgeEntry, ProvenanceMode, StructValue};
use serde::Serialize;
use serde_json::Value;

use super::{ComponentEvidence, TestResult};
use crate::real_archive_catalog_table_parity::{
    Origins, first_difference, project_full_value, require_marker_inventory, wire_row,
};
use crate::real_archive_item_components::component_rows;
use crate::real_archive_item_durability::Trace;
use crate::real_archive_scoped_equipment_sdk::equipment_input::exact_record_path_filter;
use crate::real_archive_shop_inventory_v3::verify_build;

#[cfg(test)]
#[path = "authored_component_catalog_test.rs"]
mod tests;

pub(crate) struct CatalogComponentEvidence<'source> {
    original: ComponentEvidence<'source>,
    archive: &'source Archive,
    entry: &'source DataForgeEntry,
}

impl<'source> CatalogComponentEvidence<'source> {
    pub(crate) fn new(
        archive: &'source Archive,
        entry: &'source DataForgeEntry,
        forge: &'source DataForge<'source>,
        build: &'source Build,
    ) -> TestResult<Self> {
        Ok(Self {
            original: ComponentEvidence::new(forge, entry.origin(), build)?,
            archive,
            entry,
        })
    }

    pub(crate) fn verify<Row: Serialize>(
        &self,
        snapshot: &EquipmentSnapshot<'_, Row>,
        index: u32,
        kinds: &[&str],
        table: &str,
        owner: impl Fn(&Row) -> &ComponentOwner,
        mut compare: impl FnMut(&Row, &Value, &StructValue<'source>, &Trace<'_, 'source>) -> TestResult,
    ) -> TestResult {
        require_marker_inventory(snapshot.source_inventory())?;
        let (catalog, summary) = read_scoped_full_catalog(
            self.archive,
            self.entry,
            self.original.forge,
            index,
            ENTITY_TYPE,
        )?;
        let mut rows = component_rows(&catalog, table)?
            .into_iter()
            .filter_map(|((physical_owner, _), row)| (physical_owner == index).then_some(row));
        let mut origins = Origins::default();
        self.original
            .verify_rows(snapshot, index, kinds, &catalog, |row, slot, trace| {
                let full = rows
                    .next()
                    .ok_or("the Full producer omitted an original slot")?;
                origins.extend(summary.source_inventory(), std::slice::from_ref(full))?;
                slot.verify_owner(owner(row), full, trace)?;
                compare_marker_row(full, row)?;
                compare(row, full, slot.original, trace)
            })?;
        if rows.next().is_some() {
            return Err("the Full producer emitted extra slots for the physical owner".into());
        }
        origins.verify_in_document(&catalog)
    }
}

pub(crate) fn read_scoped_full_catalog(
    archive: &Archive,
    entry: &DataForgeEntry,
    forge: &DataForge<'_>,
    index: u32,
    family: &str,
) -> TestResult<(Value, CatalogSummary)> {
    let filter = exact_record_path_filter(forge, index, family)?;
    let options = CatalogOptions {
        filter: Some(&filter),
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..CatalogOptions::new(UNIX_EPOCH)
    };
    let (bytes, summary) =
        build_catalog_from(archive, entry, options.with_full_provenance())?.into_parts();
    let catalog = serde_json::from_slice(&bytes)?;
    verify_build(archive, &catalog)?;
    if summary.source_inventory().provenance_mode() != ProvenanceMode::Full {
        return Err("the standalone component producer must retain the Full profile".into());
    }
    Ok((catalog, summary))
}

pub(crate) fn compare_marker_row(full: &Value, actual: &impl Serialize) -> TestResult {
    let mut expected = full.clone();
    project_full_value(&mut expected)?;
    if let Some(path) = first_difference(&expected, &wire_row(actual)?) {
        return Err(format!(
            "the public equipment SDK row differs from the Full producer at {path}"
        )
        .into());
    }
    Ok(())
}
