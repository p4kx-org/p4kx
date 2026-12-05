// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_export::{CatalogOptions, CatalogSummary, build_catalog_from};
use p4kx_extraction::{
    Archive, DataForgeEntry, InputScope, PhysicalSource, ProvenanceMode, SourceInventory,
    SourceUseDescription,
};
use serde_json::Value;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

pub(crate) struct FixtureCatalogs {
    pub(crate) markers: Value,
    pub(crate) full: Value,
    summary: CatalogSummary,
}

impl FixtureCatalogs {
    pub(crate) fn build(
        archive: &Archive,
        entry: &DataForgeEntry,
        options: CatalogOptions<'_>,
    ) -> TestResult<Self> {
        let marker = build_catalog_from(archive, entry, &options)?;
        let markers = marker_payload(marker.json())?;
        let full = build_catalog_from(archive, entry, options.with_full_provenance())?;
        let (json, summary) = full.into_parts();
        Ok(Self {
            markers,
            full: serde_json::from_slice(&json)?,
            summary,
        })
    }

    pub(crate) fn assert_payload(&self, path: &str) -> TestResult {
        assert!(
            self.contributors(path)?
                .iter()
                .any(|used| used.scope() == InputScope::Payload),
            "the Full Catalog field has an original payload contributor at {path}"
        );
        Ok(())
    }

    pub(crate) fn contributors(&self, path: &str) -> TestResult<Vec<&SourceUseDescription>> {
        self.observed_uses(path, true)
    }

    pub(crate) fn observed_uses(
        &self,
        path: &str,
        complete: bool,
    ) -> TestResult<Vec<&SourceUseDescription>> {
        let field = self
            .full
            .pointer(path)
            .ok_or_else(|| format!("missing original field {path}"))?;
        if field["sourceSetComplete"].as_bool() != Some(complete) {
            return Err(format!("unexpected original completeness at {path}").into());
        }
        let ids = field["sourceUsesRefs"]
            .as_array()
            .ok_or("original field use list")?;
        if complete && ids.is_empty() {
            return Err(format!("no original use at {path}").into());
        }
        ids.iter()
            .map(|id| self.resolve_use(id.as_str().ok_or("source-use ID must be text")?))
            .collect()
    }

    pub(crate) fn assert_row_sources(&self, path: &str) -> TestResult {
        self.row_sources(path).map(|_| ())
    }

    pub(crate) fn row_sources(&self, path: &str) -> TestResult<Vec<&PhysicalSource>> {
        let mut sources = BTreeSet::new();
        for used in self.row_contributors(path)? {
            sources.insert(used?.source());
        }
        let inventory = self.summary.source_inventory();
        let mut physical_sources = Vec::with_capacity(sources.len());
        for id in sources {
            let source = inventory
                .iter_sources()
                .find(|source| source.id() == id)
                .ok_or("unresolved physical source")?;
            self.assert_encoded_source(source)?;
            for ancestor in source.ancestors() {
                let physical = inventory
                    .iter_sources()
                    .find(|source| source.id() == ancestor)
                    .ok_or("unresolved physical ancestor")?;
                self.assert_encoded_source(physical)?;
            }
            physical_sources.push(source);
        }
        Ok(physical_sources)
    }

    pub(crate) fn row_contributors<'catalog>(
        &'catalog self,
        path: &str,
    ) -> TestResult<impl Iterator<Item = TestResult<&'catalog SourceUseDescription>>> {
        let row = self.full.pointer(path).ok_or("original physical row")?;
        let mut ids = BTreeSet::new();
        collect_refs(row, &mut ids)?;
        assert!(
            !ids.is_empty(),
            "the original row has observed inputs at {path}"
        );
        Ok(ids.into_iter().map(move |id| self.resolve_use(id)))
    }

    fn assert_encoded_source(&self, source: &PhysicalSource) -> TestResult {
        let row = self.encoded_row("/provenance/sources", source.id().as_str())?;
        assert_eq!(
            &serde_json::to_value(source)?,
            row,
            "the encoded physical source matches the producer inventory"
        );
        Ok(())
    }

    fn resolve_use(&self, id: &str) -> TestResult<&SourceUseDescription> {
        let used = self
            .summary
            .source_inventory()
            .iter_uses()
            .find(|used| used.id().as_str() == id)
            .ok_or_else(|| format!("unresolved original use {id}"))?;
        let row = self.encoded_row("/provenance/uses", id)?;
        assert_eq!(
            &serde_json::to_value(used)?,
            row,
            "the encoded use matches its producer inventory"
        );
        Ok(used)
    }

    fn encoded_row(&self, path: &str, id: &str) -> TestResult<&Value> {
        self.full
            .pointer(path)
            .and_then(Value::as_array)
            .and_then(|rows| rows.iter().find(|row| row["id"].as_str() == Some(id)))
            .ok_or_else(|| format!("missing encoded {id} at {path}").into())
    }
}

pub(crate) fn assert_marker_inventory(inventory: &SourceInventory) {
    assert_eq!(
        inventory.provenance_mode(),
        ProvenanceMode::MarkersOnly,
        "the query uses the public SDK evidence profile"
    );
    assert_eq!(inventory.source_count(), 0, "marker sources");
    assert_eq!(inventory.use_count(), 0, "marker uses");
}

pub(crate) fn marker_payload(bytes: &[u8]) -> TestResult<Value> {
    let mut envelope: Value = serde_json::from_slice(bytes)?;
    if envelope.get("format").and_then(Value::as_str) != Some("p4kx-catalog-markers") {
        return Err("expected the public marker profile".into());
    }
    Ok(envelope
        .get_mut("catalog")
        .ok_or("missing marker Catalog payload")?
        .take())
}

fn collect_refs<'wire>(row: &'wire Value, needed: &mut BTreeSet<&'wire str>) -> TestResult {
    if let Some(uses) = row.get("sourceUsesRefs").and_then(Value::as_array) {
        for used in uses {
            needed.insert(used.as_str().ok_or("source-use ID must be text")?);
        }
    }
    match row {
        Value::Object(fields) => {
            for value in fields.values() {
                collect_refs(value, needed)?;
            }
        }
        Value::Array(items) => {
            for value in items {
                collect_refs(value, needed)?;
            }
        }
        _ => {}
    }
    Ok(())
}
