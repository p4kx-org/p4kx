// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::loot::SubHarvestableMultiConfig;
use p4kx_export::{CatalogOptions, CatalogSummary, build_catalog_from};
use p4kx_extraction::{
    Archive, DataForgeEntry, FieldPath, SourceLocation, SourceUseDescription, SourceUseRole,
};
use serde_json::Value;

use super::{DATASET, DEPENDENCY, TestResult};
use crate::marker_projection::project_full_value;

pub(super) struct Producer {
    full: Value,
    markers: Value,
    summary: CatalogSummary,
}

impl Producer {
    pub(super) fn read(
        archive: &Archive,
        entry: &DataForgeEntry,
        options: CatalogOptions<'_>,
    ) -> TestResult<Self> {
        let producer = build_catalog_from(archive, entry, options.with_full_provenance())?;
        let (json, summary) = producer.into_parts();
        let full: Value = serde_json::from_slice(&json)?;
        let mut markers = full
            .pointer(DATASET)
            .ok_or("the Full slot presets")?
            .clone();
        project_full_value(&mut markers)?;
        Ok(Self {
            full,
            markers,
            summary,
        })
    }

    pub(super) const fn markers(&self) -> &Value {
        &self.markers
    }

    pub(super) fn assert_row_sources(
        &self,
        index: usize,
        row: &SubHarvestableMultiConfig<'_>,
    ) -> TestResult {
        for (path, origin) in row.field_origins.iter() {
            self.contributors(index, path, origin.source_set_complete())?;
        }
        Ok(())
    }

    pub(super) fn contributors(
        &self,
        index: usize,
        field: &FieldPath,
        complete: bool,
    ) -> TestResult<Vec<&SourceUseDescription>> {
        let origin = self
            .full
            .pointer(DATASET)
            .and_then(|rows| rows.get(index))
            .and_then(|row| row.get("fieldOrigins"))
            .and_then(|fields| fields.get(field.as_str()))
            .ok_or("immediate Full field origin")?;
        assert_eq!(
            origin.get("sourceSetComplete").and_then(Value::as_bool),
            Some(complete),
            "{field:?} retains the dependency read state"
        );
        origin
            .get("sourceUsesRefs")
            .and_then(Value::as_array)
            .ok_or("Full field references")?
            .iter()
            .map(|reference| {
                let id = reference.as_str().ok_or("original use ID")?;
                let used = self
                    .summary
                    .source_inventory()
                    .iter_uses()
                    .find(|used| used.id().as_str() == id)
                    .ok_or("the original use resolves in the Full producer inventory")?;
                self.assert_encoded_use(used)?;
                assert_ne!(
                    used.role(),
                    SourceUseRole::Attempted,
                    "failed reads are outside field contributions"
                );
                Ok(used)
            })
            .collect()
    }

    pub(super) fn assert_attempted_preset(&self) -> TestResult {
        let used = self
            .summary
            .source_inventory()
            .iter_uses()
            .find(|source| {
                source.role() == SourceUseRole::Attempted
                    && matches!(
                        source.location(),
                        SourceLocation::Subresource { namespace, indices, field }
                            if namespace == "dataforgeRecordBody" && field == "body"
                            && indices.as_slice() == [u64::from(DEPENDENCY)]
                    )
            })
            .ok_or("the Full producer records the actual failed preset body read")?;
        self.assert_encoded_use(used)
    }

    fn assert_encoded_use(&self, used: &SourceUseDescription) -> TestResult {
        assert_eq!(
            &serde_json::to_value(used)?,
            self.encoded_input("/provenance/uses", used.id().as_str())?,
            "the Full catalog wire preserves the original use, coordinate and role"
        );
        let inventory = self.summary.source_inventory();
        let physical = inventory
            .iter_sources()
            .find(|source| source.id() == used.source())
            .ok_or("the contributor's original physical source")?;
        for id in std::iter::once(physical.id()).chain(physical.ancestors()) {
            let source = inventory
                .iter_sources()
                .find(|source| source.id() == id)
                .ok_or("closed original physical ancestry")?;
            assert_eq!(
                &serde_json::to_value(source)?,
                self.encoded_input("/provenance/sources", id.as_str())?,
                "the Full wire retains physical identity, ancestry and encryption"
            );
        }
        Ok(())
    }

    fn encoded_input(&self, path: &str, id: &str) -> TestResult<&Value> {
        self.full
            .pointer(path)
            .and_then(Value::as_array)
            .and_then(|rows| {
                rows.iter()
                    .find(|row| row.get("id").and_then(Value::as_str) == Some(id))
            })
            .ok_or_else(|| format!("missing encoded input {id} at {path}").into())
    }
}
