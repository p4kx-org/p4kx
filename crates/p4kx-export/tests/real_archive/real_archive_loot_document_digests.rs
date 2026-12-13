// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_export::catalog_queries::loot::LootDocumentSnapshot;
use serde::de::{DeserializeSeed, Deserializer};
use serde_json::Value;

use super::super::{
    BoundMeasurement, Counts, SOURCES, TestResult, USES, measurement, require_marker_inventory,
    wire_row,
};
use super::wire::{OrderedRows, RowDigest};
use super::{Projection, fingerprint, verify_tables};

#[path = "real_archive_loot_document_origins.rs"]
mod origins;
use origins::DocumentOrigins;

const TABLE: &str = "/declarations/lootEntityContainerDocuments";

pub(crate) struct LootDocumentDigests {
    rows: RowDigest,
    availability: DatasetAvailability,
}

impl LootDocumentDigests {
    pub(crate) fn retain(snapshot: &LootDocumentSnapshot) -> TestResult<Self> {
        require_marker_inventory(&snapshot.source_inventory)?;
        let mut rows = OrderedRows::in_wire_order();
        rows.use_marker_projection()?;
        let mut seen = HashSet::new();
        for row in &snapshot.rows {
            let outer = row
                .containing_container()
                .value()
                .ok_or("original Loot owner Entry")?;
            let inner = row.document().value().ok_or("original nested Loot Entry")?;
            if !seen.insert((outer.entry_index(), inner.entry_index())) {
                return Err("the SDK repeats a physical Loot document".into());
            }
            rows.append_row(fingerprint(wire_row(row)?)?)?;
        }
        Ok(Self {
            rows: rows.finish(),
            availability: snapshot.availability,
        })
    }
}

impl BoundMeasurement {
    pub(crate) fn verify_loot_document_table(
        &self,
        evidence: &LootDocumentDigests,
    ) -> TestResult<Counts<1>> {
        self.watch.check()?;
        let origins = DocumentOrigins::default();
        let mut capture = measurement::normal_capture();
        capture.keep(&format!("{TABLE}/availability"));
        capture.project(
            &format!("{TABLE}/rows"),
            Projection::LootDocuments(LootDocumentProjection::Rows(evidence.rows, &origins)),
        );
        capture.project(
            SOURCES,
            Projection::LootDocuments(LootDocumentProjection::Sources(&origins)),
        );
        capture.project(
            USES,
            Projection::LootDocuments(LootDocumentProjection::Uses(&origins)),
        );
        let retained = self.read_catalog(&capture)?;
        verify_tables(
            &retained,
            &[TABLE],
            &[evidence.availability],
            &[evidence.rows],
        )?;
        let (source_uses, physical_sources) =
            DocumentOrigins::verified_counts(&retained, USES, SOURCES)?;
        self.watch.check()?;
        Ok(Counts {
            rows: [evidence.rows.count],
            source_uses,
            physical_sources,
        })
    }
}

#[derive(Clone, Copy)]
pub(in super::super) enum LootDocumentProjection<'scope> {
    Rows(RowDigest, &'scope DocumentOrigins),
    Sources(&'scope DocumentOrigins),
    Uses(&'scope DocumentOrigins),
}

impl<'de> DeserializeSeed<'de> for LootDocumentProjection<'_> {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        match self {
            Self::Rows(rows, origins) => {
                rows.read_with_witness(deserializer, |row| origins.record(row))
            }
            Self::Sources(origins) => origins.read_sources(deserializer),
            Self::Uses(origins) => origins.read_uses(deserializer),
        }
    }
}

#[cfg(test)]
#[path = "real_archive_loot_document_evidence_tests.rs"]
mod tests;
