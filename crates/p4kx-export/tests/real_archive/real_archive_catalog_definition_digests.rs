// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::path::Path;

use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_extraction::{ProvenanceMode, SourceInventory};
use serde::Serialize;
use serde_json::Value;

use super::super::digest_parity::{capture_inventory, fingerprint};
use super::super::{
    BoundMeasurement, Counts, ScopedTextProof, TestResult, collect_references,
    require_marker_inventory, wire_row,
};
use super::digest_runs::{DigestRuns, Fingerprint};
use super::wire::{DefinitionOwner, OrderedRows};
use super::{RetainedMarkerEvidence, StreamedComponentDigests, StreamedRowPaths, spill};

pub(crate) struct StreamedDefinitionDigests<'directory, const TABLES: usize> {
    owners: [DefinitionOwner; TABLES],
    available: [Option<DatasetAvailability>; TABLES],
    rows: StreamedComponentDigests<'directory, TABLES>,
    texts: ScopedTextProof,
    pending_references: HashSet<String>,
}

impl StreamedDefinitionDigests<'_, 1> {
    pub(crate) fn compare_with_retained_origins(
        self,
        measurement: &BoundMeasurement,
        path: &str,
    ) -> TestResult<Counts<1>> {
        self.compare_tables_with_retained_origins(measurement, [path])
    }
}

impl<'directory, const TABLES: usize> StreamedDefinitionDigests<'directory, TABLES> {
    pub(crate) fn new(directory: &'directory Path, owners: [DefinitionOwner; TABLES]) -> Self {
        Self {
            available: [None; TABLES],
            rows: StreamedComponentDigests {
                rows: owners.map(OrderedRows::with_definition),
                uses: DigestRuns::new(directory),
                sources: DigestRuns::new(directory),
            },
            owners,
            texts: ScopedTextProof::default(),
            pending_references: HashSet::new(),
        }
    }

    pub(crate) fn retain(
        &mut self,
        table: usize,
        availability: DatasetAvailability,
        rows: &[impl Serialize],
        inventory: &SourceInventory,
    ) -> TestResult {
        self.record_availability(table, availability)?;
        let markers_only = inventory.provenance_mode() == ProvenanceMode::MarkersOnly;
        if markers_only {
            self.prepare_marker_table(table)?;
        }
        let mut identities = HashSet::new();
        let mut references = HashSet::new();
        for row in rows {
            let id = self.append_row(table, wire_row(row)?, &mut references)?;
            if !identities.insert(id) {
                return Err("the serialized definition family repeats a physical owner".into());
            }
        }
        if markers_only {
            if !references.is_empty() || inventory.use_count() != 0 || inventory.source_count() != 0
            {
                return Err("the marker definition table retains original evidence".into());
            }
        } else if !rows.is_empty() && references.is_empty() {
            return Err("the definition table has no contributing source uses".into());
        }
        spill_inventory(&mut self.rows, inventory, references)
    }

    pub(crate) fn retain_visited_row(
        &mut self,
        table: usize,
        row: Value,
        inventory: &SourceInventory,
    ) -> TestResult {
        let mut references = HashSet::new();
        self.append_row(table, row, &mut references)?;
        if references.is_empty() {
            return Err("the visited definition lacks contributing source uses".into());
        }
        spill_inventory(&mut self.rows, inventory, references)
    }

    pub(crate) fn prepare_marker_table(&mut self, table: usize) -> TestResult {
        self.rows
            .rows
            .get_mut(table)
            .ok_or("missing definition rows")?
            .use_marker_projection()
    }

    pub(crate) fn retain_visited_marker_row(
        &mut self,
        table: usize,
        row: Value,
        inventory: &SourceInventory,
    ) -> TestResult {
        require_marker_inventory(inventory)?;
        let mut references = HashSet::new();
        collect_references(&row, &mut references);
        if !references.is_empty() {
            return Err("a visited marker definition carries original source-use IDs".into());
        }
        self.append_wire(table, row)?;
        Ok(())
    }

    pub(crate) fn retain_marker_texts(
        &mut self,
        public: &[impl Serialize],
        protected: &[impl Serialize],
    ) -> TestResult {
        self.texts.retain_markers(public, protected)
    }

    pub(crate) fn retain_pending_row(&mut self, table: usize, row: Value) -> TestResult {
        if !add_references(&row, &mut self.pending_references) {
            return Err("the visited definition lacks contributing source uses".into());
        }
        self.append_wire(table, row)?;
        Ok(())
    }

    pub(crate) fn retain_terminal_inventory(&mut self, inventory: &SourceInventory) -> TestResult {
        if self.pending_references.is_empty() {
            return Err("no visited definition references are awaiting inventory".into());
        }
        spill_inventory(
            &mut self.rows,
            inventory,
            std::mem::take(&mut self.pending_references),
        )
    }

    pub(crate) fn record_availability(
        &mut self,
        table: usize,
        availability: DatasetAvailability,
    ) -> TestResult {
        let state = self
            .available
            .get_mut(table)
            .ok_or("unknown definition slot")?;
        if state.replace(availability).is_some() {
            return Err("a definition family was retained twice".into());
        }
        Ok(())
    }

    fn append_row(
        &mut self,
        table: usize,
        wire: Value,
        references: &mut HashSet<String>,
    ) -> TestResult<Fingerprint> {
        add_references(&wire, references);
        self.append_wire(table, wire)
    }

    fn append_wire(&mut self, table: usize, wire: Value) -> TestResult<Fingerprint> {
        let owner = self
            .owners
            .get(table)
            .ok_or("missing definition identity")?;
        let ordered = self
            .rows
            .rows
            .get_mut(table)
            .ok_or("missing definition rows")?;
        let id = owner.key(&wire)?;
        ordered.append_encounter_row(id, fingerprint(wire)?)?;
        Ok(id)
    }

    pub(crate) fn retain_texts(
        &mut self,
        public: &[impl Serialize],
        protected: &[impl Serialize],
        inventory: &SourceInventory,
    ) -> TestResult {
        self.texts.retain_with(public, protected, |wires| {
            let mut references = HashSet::new();
            for wire in wires {
                add_references(wire, &mut references);
            }
            if references.is_empty() {
                return Err("a selected text domain has no contributing source uses".into());
            }
            spill_inventory(&mut self.rows, inventory, references)
        })
    }

    pub(crate) fn compare(
        self,
        measurement: &BoundMeasurement,
        paths: [&str; TABLES],
    ) -> TestResult<Counts<TABLES>> {
        self.compare_paths(measurement, StreamedRowPaths::Tables(paths))
    }

    pub(crate) fn compare_arrays(
        self,
        measurement: &BoundMeasurement,
        paths: [&str; TABLES],
    ) -> TestResult<Counts<TABLES>> {
        self.compare_paths(measurement, StreamedRowPaths::Arrays(paths))
    }

    fn compare_paths(
        self,
        measurement: &BoundMeasurement,
        paths: StreamedRowPaths<'_, TABLES>,
    ) -> TestResult<Counts<TABLES>> {
        let availability = self.observed_availability()?;
        measurement.verify_streamed_scope(
            paths,
            availability,
            self.rows,
            Some(&self.texts),
            |_| {},
            |_| Ok(()),
        )
    }

    pub(crate) fn compare_tables_with_retained_origins(
        self,
        measurement: &BoundMeasurement,
        paths: [&str; TABLES],
    ) -> TestResult<Counts<TABLES>> {
        let availability = self.observed_availability()?;
        measurement.verify_retained_marker_scope(
            StreamedRowPaths::Tables(paths),
            availability,
            RetainedMarkerEvidence {
                rows: self.rows.rows.map(OrderedRows::finish),
                members: &[],
                texts: Some(&self.texts),
            },
            |_| {},
            |_| Ok(()),
        )
    }

    fn observed_availability(&self) -> TestResult<[DatasetAvailability; TABLES]> {
        if !self.pending_references.is_empty() {
            return Err("the visited definitions lack their terminal source inventory".into());
        }
        self.available
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .ok_or("a definition availability observation is missing")?
            .try_into()
            .map_err(|_| "the definition observation count differs".into())
    }
}

fn add_references(wire: &Value, retained: &mut HashSet<String>) -> bool {
    let mut references = HashSet::new();
    collect_references(wire, &mut references);
    let has_references = !references.is_empty();
    for reference in references {
        if !retained.contains(reference) {
            retained.insert(reference.to_owned());
        }
    }
    has_references
}

fn spill_inventory<const TABLES: usize>(
    custody: &mut StreamedComponentDigests<'_, TABLES>,
    inventory: &SourceInventory,
    references: HashSet<String>,
) -> TestResult {
    if references.is_empty() {
        return Ok(());
    }
    capture_inventory(
        inventory,
        references,
        |id, row| spill(&mut custody.uses, id, row),
        |id, row| spill(&mut custody.sources, id, row),
    )
}

#[path = "real_archive_catalog_definition_digests_tests.rs"]
mod tests;
