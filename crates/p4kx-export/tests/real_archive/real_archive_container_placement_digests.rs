// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::path::Path;

use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_export::catalog_queries::starmap::ContainerPlacementEvent;
use serde::Serialize;
use serde_json::Value;

use super::super::digest_parity::fingerprint;
use super::super::{BoundMeasurement, Counts, TestResult, collect_references, wire_row};
use super::StreamedComponentDigests;
use super::digest_runs::DigestRuns;
use super::wire::{OrderedRows, encounter_key};

const TABLES: [&str; 2] = [
    "/placements/containerInstances",
    "/placements/unresolvedContainerLinks",
];

pub(crate) struct StreamedPlacementDigests<'directory> {
    comparison: StreamedComponentDigests<'directory, 2>,
}

impl<'directory> StreamedPlacementDigests<'directory> {
    pub(crate) fn new(directory: &'directory Path) -> TestResult<Self> {
        let mut rows = std::array::from_fn(|_| OrderedRows::in_encounter_order());
        for row in &mut rows {
            row.use_marker_projection()?;
        }
        Ok(Self {
            comparison: StreamedComponentDigests {
                rows,
                uses: DigestRuns::new(directory),
                sources: DigestRuns::new(directory),
            },
        })
    }

    pub(crate) fn observe(&mut self, event: &ContainerPlacementEvent<'_>) -> TestResult {
        let [instances, unresolved] = &mut self.comparison.rows;
        match event {
            ContainerPlacementEvent::Instance(row) => retain_row(instances, row),
            ContainerPlacementEvent::UnresolvedLink(row) => retain_row(unresolved, row),
            ContainerPlacementEvent::RootCompleted(_) => Ok(()),
            _ => Err("unsupported container placement witness event".into()),
        }
    }
}

fn retain_row(ordered: &mut OrderedRows, row: &impl Serialize) -> TestResult {
    let wire = wire_row(row)?;
    let key = encounter_key(&wire)?;
    let mut references = HashSet::new();
    collect_references(&wire, &mut references);
    if !references.is_empty() {
        return Err("a marker-only placement row retained source references".into());
    }
    ordered.append_encounter_row(key, fingerprint(wire)?)
}

pub(super) fn collect_input_refs(value: &Value, sources: &mut HashSet<String>) -> TestResult {
    match value {
        Value::Array(values) => {
            for value in values {
                collect_input_refs(value, sources)?;
            }
        }
        Value::Object(fields) => {
            for (name, field) in fields {
                if name == "inputRef" {
                    let reference = field.as_str().ok_or("a physical inputRef is not an ID")?;
                    if !sources.contains(reference) {
                        sources.insert(reference.to_owned());
                    }
                } else {
                    collect_input_refs(field, sources)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

impl BoundMeasurement {
    pub(crate) fn verify_streamed_placement_tables(
        &self,
        availability: DatasetAvailability,
        evidence: StreamedPlacementDigests<'_>,
    ) -> TestResult<Counts<2>> {
        self.verify_streamed_component_tables(TABLES, [availability; 2], evidence.comparison)
    }
}
