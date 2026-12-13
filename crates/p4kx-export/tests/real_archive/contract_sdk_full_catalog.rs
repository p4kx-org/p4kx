// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::ContractOccurrence;
use p4kx_export::{
    CatalogOptions, CatalogPublicationMode, CatalogSummary, Filter, build_catalog_from,
};
use p4kx_extraction::{Archive, DataForgeEntry, RecordTree, SourceInventory};
use serde_json::Value;

use super::TestResult;

pub(super) struct Owners<'archive> {
    archive: &'archive Archive,
    input: &'archive DataForgeEntry,
    catalogs: BTreeMap<String, Catalog>,
}

impl<'archive> Owners<'archive> {
    pub(super) const fn new(archive: &'archive Archive, input: &'archive DataForgeEntry) -> Self {
        Self {
            archive,
            input,
            catalogs: BTreeMap::new(),
        }
    }

    pub(super) const fn input(&self) -> &'archive DataForgeEntry {
        self.input
    }

    pub(super) fn for_tree(&mut self, tree: &RecordTree<'_>) -> TestResult<&Catalog> {
        Ok(match self.catalogs.entry(tree.record_path().to_owned()) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let catalog = Catalog::read(self.archive, self.input, entry.key())?;
                entry.insert(catalog)
            }
        })
    }
}

pub(super) struct Catalog {
    summary: CatalogSummary,
    generators: Vec<Value>,
    contracts: Vec<Value>,
}

impl Catalog {
    fn read(archive: &Archive, input: &DataForgeEntry, path: &str) -> TestResult<Self> {
        let filter = Filter::new(path);
        let options = CatalogOptions {
            filter: Some(&filter),
            publication_mode: CatalogPublicationMode::DiagnosticPartial,
            ..CatalogOptions::new(UNIX_EPOCH)
        };
        let (json, summary) =
            build_catalog_from(archive, input, options.with_full_provenance())?.into_parts();
        let mut catalog: Value = serde_json::from_slice(&json)?;
        crate::real_archive_shop_inventory_v3::verify_build(archive, &catalog)?;
        Ok(Self {
            summary,
            generators: take_rows(&mut catalog, "/definitions/contractGenerators/rows")?,
            contracts: take_rows(&mut catalog, "/projections/contracts/rows")?,
        })
    }

    pub(super) fn inventory(&self) -> &SourceInventory {
        self.summary.source_inventory()
    }

    pub(super) fn generator(&self, index: u32) -> TestResult<&Value> {
        unique(&self.generators, |row| {
            row.pointer("/recordIndex/value").and_then(Value::as_u64) == Some(u64::from(index))
        })
    }

    pub(super) fn contract(&self, occurrence: &ContractOccurrence) -> TestResult<&Value> {
        const SLOTS: [&str; 4] = ["recordIndex", "handler", "contract", "subContract"];
        let expected = serde_json::to_value(occurrence)?;
        unique(&self.contracts, |row| {
            row.get("source").is_some_and(|source| {
                SLOTS
                    .iter()
                    .all(|slot| source.get(slot) == expected.get(slot))
            })
        })
    }
}

fn unique(rows: &[Value], matches: impl Fn(&Value) -> bool) -> TestResult<&Value> {
    let mut selected = rows.iter().filter(|row| matches(row));
    let row = selected
        .next()
        .ok_or("the Full Catalog omitted the selected physical owner or logical slot")?;
    if selected.next().is_some() {
        return Err("the Full Catalog repeats the selected original occurrence".into());
    }
    Ok(row)
}

fn take_rows(catalog: &mut Value, path: &str) -> TestResult<Vec<Value>> {
    if let Some(Value::Array(rows)) = catalog.pointer_mut(path).map(Value::take) {
        Ok(rows)
    } else {
        Err(format!("the Full Catalog omitted {path}").into())
    }
}
