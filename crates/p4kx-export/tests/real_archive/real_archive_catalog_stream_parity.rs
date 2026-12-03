// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::path::Path;

use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_extraction::SourceInventory;
use serde::Serialize;
use serde_json::Value;

use super::compare_rows::Projection;
use super::digest_parity::{PhysicalSlot, capture_inventory, fingerprint, row_fingerprint};
use super::{BoundMeasurement, Counts, SOURCES, ScopedTextProof, TestResult, USES, measurement};
use crate::catalog_capture::CatalogCapture;

#[path = "real_archive_catalog_definition_digests.rs"]
mod definitions;
#[path = "real_archive_catalog_digest_runs.rs"]
mod digest_runs;
#[path = "real_archive_installed_flight_digests.rs"]
mod flight;
#[path = "real_archive_facility_interior_digests.rs"]
mod interior;
#[path = "real_archive_catalog_ship_loadout_rows.rs"]
mod interior_loadouts;
#[path = "real_archive_loot_document_digests.rs"]
mod loot_documents;
#[path = "real_archive_loot_harvest_digests.rs"]
mod loot_harvest;
#[path = "real_archive_mission_configuration_digests.rs"]
mod mission;
#[path = "real_archive_mission_context_routes_sdk.rs"]
mod mission_routes;
#[path = "real_archive_container_placement_digests.rs"]
mod placement;
#[path = "real_archive_retained_marker_stream.rs"]
mod retained_marker;
#[path = "real_archive_retained_slot_tables.rs"]
mod retained_slots;
#[path = "real_archive_weapon_animation_graph_sdk.rs"]
mod weapon_animation;
#[path = "real_archive_catalog_stream_wire.rs"]
mod wire;

pub(crate) use definitions::StreamedDefinitionDigests;
use digest_runs::{DigestRuns, OriginDigest};
pub(crate) use flight::StreamedFlightDigests;
pub(crate) use interior::StreamedInteriorDigests;
pub(super) use interior_loadouts::ShipLoadoutRows;
pub(crate) use loot_documents::LootDocumentDigests;
pub(super) use loot_documents::LootDocumentProjection;
pub(crate) use loot_harvest::{LootHarvestDataset, LootHarvestDigests};
pub(crate) use mission::{MissionDisposition, StreamedMissionDigests};
pub(super) use mission::{MissionDispositionRows, MissionRows, MissionUses};
pub(crate) use placement::StreamedPlacementDigests;
use retained_marker::RetainedMarkerEvidence;
pub(crate) use wire::DefinitionOwner;
use wire::OrderedRows;
pub(super) use wire::{RowDigest, StreamOrigins};

pub(crate) struct StreamedComponentDigests<'directory, const TABLES: usize = 1> {
    rows: [OrderedRows; TABLES],
    uses: DigestRuns<'directory>,
    sources: DigestRuns<'directory>,
}

impl<'directory> StreamedComponentDigests<'directory> {
    pub(crate) fn new(directory: &'directory Path) -> Self {
        Self::for_tables(directory)
    }

    pub(crate) fn retain_owner<Row: Serialize>(
        &mut self,
        rows: &[Row],
        slot: impl Fn(&Row) -> TestResult<PhysicalSlot>,
        inventory: &SourceInventory,
    ) -> TestResult {
        self.retain_table_owner(0, rows, slot, inventory)
    }
}

impl<'directory, const TABLES: usize> StreamedComponentDigests<'directory, TABLES> {
    pub(crate) fn for_tables(directory: &'directory Path) -> Self {
        Self {
            rows: std::array::from_fn(|_| OrderedRows::default()),
            uses: DigestRuns::new(directory),
            sources: DigestRuns::new(directory),
        }
    }

    pub(crate) fn retain_table_owner<Row: Serialize>(
        &mut self,
        table: usize,
        rows: &[Row],
        slot: impl Fn(&Row) -> TestResult<PhysicalSlot>,
        inventory: &SourceInventory,
    ) -> TestResult {
        let ordered = self
            .rows
            .get_mut(table)
            .ok_or("unknown component comparison table")?;
        if rows.is_empty() {
            return Ok(());
        }
        let mut references = HashSet::new();
        for row in rows {
            let digest = row_fingerprint(row, &mut references)?;
            ordered.append(slot(row)?, digest)?;
        }
        capture_inventory(
            inventory,
            references,
            |id, row| spill(&mut self.uses, id, row),
            |id, row| spill(&mut self.sources, id, row),
        )
    }
}

fn spill(runs: &mut DigestRuns<'_>, id: impl Into<Box<str>>, row: Value) -> TestResult {
    runs.push(OriginDigest {
        id: id.into(),
        payload: fingerprint(row)?,
    })?;
    Ok(())
}

impl BoundMeasurement {
    pub(crate) fn verify_streamed_component_table(
        &self,
        path: &str,
        availability: DatasetAvailability,
        evidence: StreamedComponentDigests<'_>,
    ) -> TestResult<Counts<1>> {
        self.verify_streamed_component_tables([path], [availability], evidence)
    }

    pub(crate) fn verify_streamed_component_tables<const TABLES: usize>(
        &self,
        paths: [&str; TABLES],
        availability: [DatasetAvailability; TABLES],
        evidence: StreamedComponentDigests<'_, TABLES>,
    ) -> TestResult<Counts<TABLES>> {
        self.verify_streamed_tables(paths, availability, evidence, |_| {}, |_| Ok(()))
    }

    fn verify_streamed_tables<const TABLES: usize>(
        &self,
        paths: [&str; TABLES],
        availability: [DatasetAvailability; TABLES],
        evidence: StreamedComponentDigests<'_, TABLES>,
        extend_capture: impl for<'scope> FnOnce(&mut CatalogCapture<Projection<'scope>>),
        verify_extra: impl FnOnce(&Value) -> TestResult,
    ) -> TestResult<Counts<TABLES>> {
        self.verify_streamed_scope(
            StreamedRowPaths::Tables(paths),
            availability,
            evidence,
            None,
            extend_capture,
            verify_extra,
        )
    }

    fn verify_streamed_scope<const TABLES: usize>(
        &self,
        paths: StreamedRowPaths<'_, TABLES>,
        availability: [DatasetAvailability; TABLES],
        evidence: StreamedComponentDigests<'_, TABLES>,
        texts: Option<&ScopedTextProof>,
        extend_capture: impl for<'scope> FnOnce(&mut CatalogCapture<Projection<'scope>>),
        verify_extra: impl FnOnce(&Value) -> TestResult,
    ) -> TestResult<Counts<TABLES>> {
        self.watch.check()?;
        let rows = evidence.rows.map(OrderedRows::finish);
        let uses = evidence.uses.finish()?;
        let sources = evidence.sources.finish()?;
        let have_full_rows = rows.iter().any(RowDigest::has_full_rows);
        if (uses.count() != 0) != have_full_rows || (sources.count() != 0) != have_full_rows {
            return Err("the streamed component scope has incomplete original evidence".into());
        }
        let mut capture = measurement::normal_capture();
        paths.project(&mut capture, &availability, &rows, Projection::StreamRows)?;
        capture.project(USES, Projection::StreamOrigins(StreamOrigins(&uses)));
        capture.project(SOURCES, Projection::StreamOrigins(StreamOrigins(&sources)));
        if let Some(texts) = texts {
            texts.project(&mut capture);
        }
        extend_capture(&mut capture);
        let catalog = self.read_catalog(&capture)?;
        verify_extra(&catalog)?;
        if let Some(texts) = texts {
            texts.verify(&catalog)?;
        }
        paths.verify(&catalog, &availability, &rows)?;
        if catalog.pointer(USES) != Some(&Value::from(uses.count()))
            || catalog.pointer(SOURCES) != Some(&Value::from(sources.count()))
        {
            return Err("streamed Catalog source-use or physical-source counts differ".into());
        }
        self.watch.check()?;
        Ok(Counts {
            rows: rows.map(|row| row.count),
            source_uses: usize::try_from(uses.count())?,
            physical_sources: usize::try_from(sources.count())?,
        })
    }
}

#[derive(Clone, Copy)]
enum StreamedRowPaths<'scope, const TABLES: usize> {
    Tables([&'scope str; TABLES]),
    Arrays([&'scope str; TABLES]),
}

impl<const TABLES: usize> StreamedRowPaths<'_, TABLES> {
    fn project<'scope>(
        &self,
        capture: &mut CatalogCapture<Projection<'scope>>,
        availability: &[DatasetAvailability; TABLES],
        rows: &[RowDigest; TABLES],
        mut projection: impl FnMut(RowDigest) -> Projection<'scope>,
    ) -> TestResult {
        match self {
            Self::Tables(paths) => project_tables(capture, paths, availability, rows, projection),
            Self::Arrays(paths) => {
                for ((path, row), state) in paths.iter().zip(rows).zip(availability) {
                    require_availability(path, *state, row.count)?;
                    capture.project(path, projection(*row));
                }
                Ok(())
            }
        }
    }

    fn verify(
        &self,
        catalog: &Value,
        availability: &[DatasetAvailability; TABLES],
        rows: &[RowDigest; TABLES],
    ) -> TestResult {
        match self {
            Self::Tables(paths) => verify_tables(catalog, paths, availability, rows),
            Self::Arrays(paths) => {
                for (path, row) in paths.iter().zip(rows) {
                    if catalog.pointer(path) != Some(&Value::from(row.count)) {
                        return Err(
                            format!("{path}: streamed Catalog array row count differs").into()
                        );
                    }
                }
                Ok(())
            }
        }
    }
}

fn project_tables<'scope, const TABLES: usize>(
    capture: &mut CatalogCapture<Projection<'scope>>,
    paths: &[&str; TABLES],
    availability: &[DatasetAvailability; TABLES],
    rows: &[RowDigest; TABLES],
    mut projection: impl FnMut(RowDigest) -> Projection<'scope>,
) -> TestResult {
    for ((path, row), state) in paths.iter().zip(rows).zip(availability) {
        require_availability(path, *state, row.count)?;
        capture.keep(&format!("{path}/availability"));
        capture.project(&format!("{path}/rows"), projection(*row));
    }
    Ok(())
}

fn require_availability(path: &str, availability: DatasetAvailability, rows: usize) -> TestResult {
    match availability {
        DatasetAvailability::Available => Ok(()),
        DatasetAvailability::Absent if rows == 0 => Ok(()),
        _ => {
            Err(format!("{path}: the streamed component family has incomplete availability").into())
        }
    }
}

fn verify_tables<const TABLES: usize>(
    catalog: &Value,
    paths: &[&str; TABLES],
    availability: &[DatasetAvailability; TABLES],
    rows: &[RowDigest; TABLES],
) -> TestResult {
    for ((path, availability), rows) in paths.iter().zip(availability).zip(rows) {
        let table = catalog
            .pointer(path)
            .ok_or_else(|| format!("missing Normal component table {path}"))?;
        if table.get("availability") != Some(&serde_json::to_value(availability)?)
            || table.get("rows") != Some(&Value::from(rows.count))
        {
            return Err(
                format!("{path}: streamed Catalog row count or availability differs").into(),
            );
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "real_archive_catalog_stream_parity_tests.rs"]
mod tests;
