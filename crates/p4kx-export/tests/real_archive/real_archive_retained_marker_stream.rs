// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::DatasetAvailability;
use serde::Serialize;
use serde_json::Value;

use super::super::digest_parity::{PhysicalSlot, fingerprint};
use super::super::retained_origins::{
    RetainedOriginClosure, RetainedOriginProjection, verify_members,
};
use super::super::wire_row;
use super::wire::{OrderedRows, RowDigest};
use super::{
    BoundMeasurement, Counts, Projection, ScopedTextProof, StreamedRowPaths, TestResult,
    measurement,
};
use crate::catalog_capture::CatalogCapture;

#[path = "real_archive_retained_mission_sets_tests.rs"]
mod mission_set_tests;
#[path = "real_archive_retained_topology_tests.rs"]
mod topology_tests;

impl<const TABLES: usize> StreamedRowPaths<'_, TABLES> {
    pub(in super::super) fn project_retained<'scope>(
        &self,
        capture: &mut CatalogCapture<Projection<'scope>>,
        availability: &[DatasetAvailability; TABLES],
        rows: &[RowDigest; TABLES],
        origins: &'scope RetainedOriginClosure,
    ) -> TestResult {
        self.project(capture, availability, rows, |path, rows| match path {
            super::MISSION_PROPERTY_SETS => Projection::MissionPropertySets(rows, origins),
            _ => {
                Projection::RetainedOrigins(RetainedOriginProjection::for_rows(path, rows, origins))
            }
        })
    }
}

pub(crate) struct StreamedMarkerComponents<const TABLES: usize> {
    rows: [OrderedRows; TABLES],
}

pub(crate) struct MarkerTable<'scope>(&'scope mut OrderedRows);

impl MarkerTable<'_> {
    pub(crate) fn retain<Row: Serialize>(
        &mut self,
        rows: &[Row],
        slot: impl Fn(&Row) -> TestResult<PhysicalSlot>,
    ) -> TestResult {
        for row in rows {
            self.0.append(slot(row)?, fingerprint(wire_row(row)?)?)?;
        }
        Ok(())
    }

    pub(crate) fn sequence_hex(&self) -> TestResult<String> {
        Ok(super::super::hex_digest(self.0.sequence_digest())?)
    }
}

impl<const TABLES: usize> StreamedMarkerComponents<TABLES> {
    pub(crate) fn new() -> TestResult<Self> {
        let mut rows = std::array::from_fn(|_| OrderedRows::default());
        for table in &mut rows {
            table.use_marker_projection()?;
        }
        Ok(Self { rows })
    }

    pub(crate) fn retain<Row: Serialize>(
        &mut self,
        table: usize,
        rows: &[Row],
        slot: impl Fn(&Row) -> TestResult<PhysicalSlot>,
    ) -> TestResult {
        self.table(table)?.retain(rows, slot)
    }

    pub(crate) fn table(&mut self, index: usize) -> TestResult<MarkerTable<'_>> {
        Ok(MarkerTable(
            self.rows
                .get_mut(index)
                .ok_or("unknown marker component table")?,
        ))
    }

    pub(crate) fn compare(
        self,
        measurement: &BoundMeasurement,
        paths: [&str; TABLES],
        availability: [DatasetAvailability; TABLES],
    ) -> TestResult<Counts<TABLES>> {
        measurement.verify_retained_marker_scope(
            StreamedRowPaths::Tables(paths),
            availability,
            RetainedMarkerEvidence {
                rows: self.rows.map(OrderedRows::finish),
                members: &[],
                texts: None,
            },
            |_| {},
            |_| Ok(()),
        )
    }
}

#[derive(Clone, Copy)]
pub(super) struct RetainedMarkerEvidence<'scope, const TABLES: usize> {
    pub(super) rows: [RowDigest; TABLES],
    pub(super) members: &'scope [(&'scope str, &'scope Value)],
    pub(super) texts: Option<&'scope ScopedTextProof>,
}

#[test]
fn marker_sequence_binds_slot_order_and_payload_across_batches() -> TestResult {
    let slot = |index| PhysicalSlot {
        record_index: index,
        component_ordinal: 2,
    };
    let mut streams = StreamedMarkerComponents::<4>::new()?;
    let mut batches = streams.table(0)?;
    batches.retain(&[1], |_| Ok(slot(1)))?;
    batches.retain(&[2], |_| Ok(slot(2)))?;
    let expected = batches.sequence_hex()?;
    for index in [2, 1] {
        assert!(batches.retain(&[3], |_| Ok(slot(index))).is_err());
    }

    let mut whole = streams.table(1)?;
    whole.retain(&[1, 2], |index| Ok(slot(*index)))?;
    assert_eq!(whole.sequence_hex()?, expected);

    let mut relocated = streams.table(2)?;
    relocated.retain(&[1, 2], |index| Ok(slot(*index + 1)))?;
    assert_ne!(relocated.sequence_hex()?, expected);

    let mut changed = streams.table(3)?;
    changed.retain(&[1], |_| Ok(slot(1)))?;
    changed.retain(&[3], |_| Ok(slot(2)))?;
    assert_ne!(changed.sequence_hex()?, expected);
    Ok(())
}

#[test]
fn streamed_marker_components_compare_full_rows_in_physical_slot_order() -> TestResult {
    use serde::de::DeserializeSeed as _;
    use serde_json::json;

    let full = |ordinal, reference| {
        json!({
            "ownerRecordIndex": {"state":"present","value":7},
            "componentOrdinal": {"state":"present","value":ordinal},
            "enabled": {"state":"present","value":true,"containsEncryptedSource":true,
                        "sourceSetComplete":true,"sourceUsesRefs":[reference]}
        })
    };
    let first = full(0, "primary");
    let second = full(2, "secondary");
    let mut observation = StreamedMarkerComponents::<1>::new()?;
    for (ordinal, row) in [(0, &first), (2, &second)] {
        let mut marker = row.clone();
        super::super::project_full_value(&mut marker)?;
        observation.retain(0, &[marker], |_| {
            Ok(PhysicalSlot {
                record_index: 7,
                component_ordinal: ordinal,
            })
        })?;
    }
    let [observed] = observation.rows;
    let digest = observed.finish();
    assert_eq!(digest.deserialize(json!([first, second]))?, json!(2));
    assert!(
        digest.deserialize(json!([second, first])).is_err(),
        "marker parity preserves distinct physical component slots"
    );
    let mut changed = second;
    *changed
        .pointer_mut("/enabled/containsEncryptedSource")
        .ok_or("fixture encryption marker")? = json!(false);
    assert!(
        digest.deserialize(json!([first, changed])).is_err(),
        "a changed encryption marker fails with otherwise identical values"
    );
    Ok(())
}

impl BoundMeasurement {
    pub(super) fn verify_retained_marker_scope<const TABLES: usize>(
        &self,
        paths: StreamedRowPaths<'_, TABLES>,
        availability: [DatasetAvailability; TABLES],
        evidence: RetainedMarkerEvidence<'_, TABLES>,
        extend_capture: impl for<'scope> FnOnce(&mut CatalogCapture<Projection<'scope>>),
        verify_extra: impl FnOnce(&Value) -> TestResult,
    ) -> TestResult<Counts<TABLES>> {
        self.verify_retained_marker_scope_with_origins(
            paths,
            availability,
            evidence,
            &RetainedOriginClosure::default(),
            |capture, _| extend_capture(capture),
            verify_extra,
        )
    }

    pub(super) fn verify_retained_marker_scope_with_origins<const TABLES: usize>(
        &self,
        paths: StreamedRowPaths<'_, TABLES>,
        availability: [DatasetAvailability; TABLES],
        evidence: RetainedMarkerEvidence<'_, TABLES>,
        origins: &RetainedOriginClosure,
        extend_capture: impl for<'scope> FnOnce(
            &mut CatalogCapture<Projection<'scope>>,
            &'scope RetainedOriginClosure,
        ),
        verify_extra: impl FnOnce(&Value) -> TestResult,
    ) -> TestResult<Counts<TABLES>> {
        self.watch.check()?;
        let RetainedMarkerEvidence {
            rows,
            members,
            texts,
        } = evidence;
        if rows.iter().any(RowDigest::has_full_rows) {
            return Err("retained marker verification requires SDK marker rows".into());
        }
        let mut capture = measurement::normal_capture();
        paths.project_retained(&mut capture, &availability, &rows, origins)?;
        for &(path, _) in members {
            origins.project_member(&mut capture, path);
        }
        if let Some(texts) = texts {
            texts.project_retained_markers(&mut capture, origins);
        }
        origins.project(&mut capture);
        extend_capture(&mut capture, origins);
        let catalog = self.read_catalog(&capture)?;
        verify_extra(&catalog)?;
        paths.verify(&catalog, &availability, &rows)?;
        verify_members(&catalog, members)?;
        if let Some(texts) = texts {
            texts.verify(&catalog)?;
        }
        let (source_uses, physical_sources) =
            self.verify_retained_origin_counts(origins, &catalog)?;
        self.watch.check()?;
        Ok(Counts {
            rows: rows.map(|row| row.count),
            source_uses,
            physical_sources,
        })
    }
}
